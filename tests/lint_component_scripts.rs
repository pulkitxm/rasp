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
            for text in [text.to_owned(), text.replace('\n', "\r\n")] {
                let dir = folder(&[RULES, (file, &text)]);
                let (code, said) = lint(dir.path(), &[]);
                assert!(said.contains("no-debugger"), "{file}, {name}: {said}");
                assert_eq!(code, Some(1), "{file}, {name}: {said}");
            }
        }
    }
}

#[test]
fn a_mark_of_a_comment_in_a_component_hides_no_script() {
    for before in [
        "<div title=\"<!--\">Tea</div>",
        "<div on:click={() => tea(\"<!--\")}>Tea</div>",
        "<script>\n  tea = \"<!--\";\n</script>",
        "<!-- tea --!>",
        "<style>\n  a { content: \"<!--\"; }\n</style>",
        "<!-- <script>debugger;</script> -->",
        "1 <!-- 2",
        "<a {",
        "{/* the <style> below is for all pages, as is <title> */}\n<script>\n  tea();\n</script>\n<style>a {}</style><title>a</title>",
        "<p>Don't</p>\n<!-- é --><p>日 < 1 <b && 2</p>",
    ] {
        for file in ["a.vue", "a.svelte", "a.astro"] {
            let text = format!("{before}\n<script>\n  debugger;\n</script>\n");
            let dir = folder(&[RULES, (file, &text)]);
            let (code, said) = lint(dir.path(), &["-f", "unix"]);
            let place = format!("{file}:{}:3:", before.lines().count() + 2);
            assert!(said.contains(&place), "{file}, {before}: {said}");
            assert_eq!(said.matches("no-debugger").count(), 1, "{file}: {said}");
            assert_eq!(code, Some(1), "{file}, {before}: {said}");
        }
    }
}

#[test]
fn a_script_that_closes_itself_and_data_are_not_read_as_code() {
    for file in ["a.vue", "a.svelte", "a.astro"] {
        let text = "<script src=\"x.js\" />\n<script>\ndebugger;\n</script>\n";
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &["-f", "unix"]);
        assert!(said.contains(&format!("{file}:3:1:")), "{file}: {said}");
        assert_eq!(
            said.matches(&format!("{file}:")).count(),
            1,
            "{file}: {said}"
        );
        assert_eq!(code, Some(1), "{file}: {said}");
    }
    let text = "<svelte:head>\n<script type=\"application/ld+json\">\n{ \"@context\": \"https://schema.org\" }\n</script>\n</svelte:head>\n<script>\ndebugger;\n</script>\n";
    let dir = folder(&[RULES, ("a.svelte", text)]);
    let (code, said) = lint(dir.path(), &["-f", "unix"]);
    assert!(said.contains("a.svelte:7:1:"), "{said}");
    assert_eq!(said.matches("a.svelte:").count(), 1, "{said}");
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn a_script_below_structured_data_in_a_text_is_read() {
    let data = "<script type=\"application/ld+json\">${JSON.stringify(a)}<\\/script>";
    let script = "<script>\ndebugger;\n</script>\n";
    for (file, text) in [
        (
            "a.svelte",
            format!("<svelte:head>\n{{@html `{data}`}}\n</svelte:head>\n{script}"),
        ),
        (
            "a.astro",
            format!("---\nconst a = 1;\n---\n<Fragment set:html={{`{data}`}} />\n{script}"),
        ),
        (
            "a.vue",
            format!("<template>\n<p v-html='`{data}`' />\n</template>\n{script}"),
        ),
    ] {
        let line = text.lines().position(|line| line == "debugger;").unwrap() + 1;
        let dir = folder(&[RULES, (file, &text)]);
        let (code, said) = lint(dir.path(), &["-f", "unix"]);
        assert!(said.contains(&format!("{file}:{line}:1:")), "{said}");
        assert_eq!(said.matches(&format!("{file}:")).count(), 1, "{said}");
        assert_eq!(code, Some(1), "{file}: {said}");
    }
}

#[test]
fn an_element_whose_name_starts_like_a_script_is_no_script() {
    for file in ["a.vue", "a.svelte", "a.astro"] {
        let text =
            "<script-loader>Not a script, is it?</script-loader>\n<script>\ndebugger;\n</script>\n";
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &["-f", "unix"]);
        assert!(said.contains(&format!("{file}:3:1:")), "{file}: {said}");
        assert_eq!(said.matches(&format!("{file}:")).count(), 1, "{said}");
        assert_eq!(code, Some(1), "{file}: {said}");
    }
}

#[test]
fn a_style_that_is_only_named_in_front_of_a_script_hides_nothing() {
    for (file, text) in [
        (
            "a.astro",
            "---\n---\n{/* the <style> below is global */}\n<script>debugger;</script>\n<style>h1{}</style>\n",
        ),
        (
            "a.vue",
            "<docs>\nIt has a <title> and a <textarea>.\n</docs>\n<script>debugger;</script>\n<template><title>a</title><textarea></textarea></template>\n",
        ),
    ] {
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &[]);
        assert!(said.contains("no-debugger"), "{file}: {said}");
        assert_eq!(code, Some(1), "{file}: {said}");
    }
}

#[test]
fn a_script_behind_others_that_hold_no_code_for_us_is_read() {
    let apart = "<script src=\"a.js\"></script>\n<script async src=\"b.js\"></script>\n<script>\ndebugger;\n</script>\n";
    for (file, text, line) in [
        ("a.vue", apart, 4),
        ("a.svelte", apart, 4),
        (
            "a.vue",
            "<script lang=\"coffee\">\na = -> b\n</script>\n<script setup>\ndebugger;\n</script>\n",
            5,
        ),
        (
            "a.vue",
            "<script name=\"language-menu\" data-lang=\"x\" lang=\"ts\">\nexport const a: number = 1;\ndebugger;\n</script>\n",
            3,
        ),
        (
            "a.vue",
            "<template>\n<code>{{ \"<style>\" }}</code>\n</template>\n<script>\ndebugger\n</script>\n<style>a{}</style>\n",
            5,
        ),
    ] {
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &["-f", "unix"]);
        assert!(
            said.contains(&format!("{file}:{line}:1:")),
            "{text}: {said}"
        );
        assert_eq!(
            said.matches(&format!("{file}:")).count(),
            1,
            "{text}: {said}"
        );
        assert_eq!(code, Some(1), "{text}: {said}");
    }
}

#[test]
fn a_script_of_svelte_goes_on_behind_a_tag_that_svelte_does_not_end_it_with() {
    let text = "<script>\n// a </script of old\ndebugger;\n</script>\n";
    let dir = folder(&[RULES, ("a.svelte", text)]);
    let (code, said) = lint(dir.path(), &[]);
    assert!(said.contains("no-debugger"), "{said}");
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn the_code_between_the_fences_of_astro_is_read() {
    for text in [
        "---\ndebugger;\n---\n<p>a</p>\n",
        "\u{feff}---\ndebugger;\n---\n<p>a</p>\n",
        "<!-- a shop -->\n---\ndebugger;\n---\n<p>a</p>\n",
        "---debugger;\n// a --- b\n---\n<p>a</p>\n",
        "---\ndebugger;\n--- <p>a</p>\n",
        "---\ndebugger;\n--- a shop\n",
        "---\ndebugger; ---\n<p>a</p>\n",
        "\u{feff}<!-- a --!>\r\n---\r\ndebugger;\r\n---<p>a</p>\r\n",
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
fn a_tag_that_never_ends_hides_no_later_quote_around_a_script() {
    let text = "<template>\n<p>a <b it's</p>\n</template>\n<script>\nexport const a = 1;\n</script>\n<p title=\"<script>debugger;</script>\">Tea</p>\n";
    for file in ["a.vue", "a.svelte", "a.astro"] {
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &[]);
        assert_eq!(code, Some(0), "{file}: {said}");
    }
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
    let dir = folder(&[
        RULES,
        (
            "a.vue",
            "<script>\nexport const a = \"<\\/b>\";\n</script>\n",
        ),
    ]);
    let (code, said) = lint(dir.path(), &[]);
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn a_fix_behind_a_byte_mark_changes_the_right_code() {
    let text = "\u{feff}<!-- é -->\r\n---\r\nlet a = 1; export { a };\r\n---\r\n<p title=\"<!--\">é</p>\r\n<script>\r\nlet b = 1; export { b };\r\n</script >\r\n";
    let rules = (".oxlintrc.json", r#"{"rules": {"prefer-const": "error"}}"#);
    let dir = folder(&[rules, ("a.astro", text)]);
    let (code, said) = lint(dir.path(), &["--fix"]);
    assert_eq!(code, Some(0), "{said}");
    let now = std::fs::read_to_string(dir.path().join("a.astro")).unwrap();
    assert_eq!(now, text.replace("let ", "const "), "{said}");
}
