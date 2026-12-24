use std::path::Path;
use std::process::Command;

fn fmt(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn formatted(name: &str, text: &str, config: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    std::fs::write(project.path().join("rasp.toml"), config).unwrap();
    std::fs::write(project.path().join(name), text).unwrap();
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(0), "{printed}");
    std::fs::read_to_string(project.path().join(name)).unwrap()
}

#[test]
fn an_address_in_a_page_is_no_comment() {
    let page = "<p>Visit https://example.com/docs <?php if($a){echo $b;} ?></p>\n";
    let after = formatted("page.php", page, "");
    assert!(after.contains("https://example.com/docs"), "{after}");
    assert!(after.contains("echo $b;"), "{after}");
    assert_ne!(after, page);
}

#[test]
fn a_comment_mark_in_a_heredoc_is_no_comment() {
    let script = "<?php\n\n$a = <<<EOT\nimage/*\nEOT;\n$f = NULL;\n";
    let after = formatted("a.php", script, "");
    assert!(after.contains("image/*"), "{after}");
    assert!(after.contains("$f = null;"), "{after}");
}

#[test]
fn a_minified_script_may_lose_its_comments() {
    let config = "[fmt.shell]\nminify = true\n";
    let after = formatted(
        "a.sh",
        "#!/bin/sh\n# hello\nif  a ; then\n  b\nfi\n",
        config,
    );
    assert_eq!(after, "#!/bin/sh\nif a;then\nb\nfi\n");
}
