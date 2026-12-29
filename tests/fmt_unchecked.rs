#[cfg(unix)]
#[path = "support/fake_formatter.rs"]
mod fake_formatter;

use std::path::Path;
use std::process::{Command, Output};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("fine.js"), "const b = 1;\n").unwrap();
    dir
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn code_and_text(mut command: Command) -> (Option<i32>, String) {
    let output = command.output().unwrap();
    (output.status.code(), printed(&output))
}

fn big_script() -> Vec<u8> {
    b"var needle=1;\n".repeat(800_000)
}

fn check_fails_for(files: &[(&str, &[u8])], rel: &str, reason: &str) {
    let dir = project();
    for (name, bytes) in files {
        write(dir.path(), name, bytes);
    }
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(2), "{rel}: {text}");
    assert!(
        text.contains(&format!("  {rel}: ")) || text.contains(&format!("failed {rel}  ")),
        "{rel} is not named: {text}"
    );
    assert!(text.contains(reason), "{rel}: {text}");

    let is_unparsed = reason == "holds code that does not parse";
    let (code, text) = code_and_text(command(dir.path(), &["fmt"]));
    assert_eq!(code, Some(if is_unparsed { 2 } else { 0 }), "{rel}: {text}");
    assert!(text.contains(rel), "{rel}: {text}");
    for (name, bytes) in files.iter().filter(|(name, _)| *name != ".prettierrc") {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            *bytes,
            "{name} was changed"
        );
    }
}

#[test]
fn check_fails_for_a_file_that_is_not_utf8() {
    check_fails_for(
        &[("latin.ts", b"const a = '\xe9';\n")],
        "latin.ts",
        "could not be read as UTF-8 text",
    );
}

#[test]
fn check_fails_for_a_file_with_a_nul_byte() {
    check_fails_for(
        &[("null.js", b"const a = '\0';\n")],
        "null.js",
        "contains a NUL byte",
    );
}

#[cfg(feature = "js")]
#[test]
fn check_fails_for_a_page_with_template_code() {
    check_fails_for(
        &[("page.html", b"<p>a   b</p>\n<%! name %>\n")],
        "page.html",
        "holds template code that a new layout could break",
    );
}

#[cfg(feature = "markup")]
const BROKEN_PARTS: [(&str, &str); 3] = [
    ("input.svelte", "<input {1a} />\n"),
    ("script.svelte", "<script>\n  let a = ;\n</script>\n"),
    (
        "own dir/style.svelte",
        "<style>\n  a { color: }}\n</style>\n",
    ),
];

#[cfg(feature = "markup")]
#[test]
fn check_fails_for_a_svelte_file_with_code_that_does_not_parse() {
    for (name, page) in BROKEN_PARTS {
        check_fails_for(
            &[(name, page.as_bytes())],
            name,
            "holds code that does not parse",
        );
        let dir = project();
        let (code, text) = piped(dir.path(), name, page.as_bytes());
        assert_eq!(code, Some(2), "{name}: {text}");
        assert!(text.contains("holds code that does not parse"), "{text}");
    }
}

#[cfg(feature = "markup")]
#[test]
fn a_svelte_file_with_code_that_does_not_parse_is_formatted_around_it() {
    let dir = project();
    let page = b"<p   class='a'>b</p>\n<input {1a} />\n";
    write(dir.path(), "a.svelte", page);
    let (code, text) = piped(dir.path(), "a.svelte", page);
    assert_eq!(code, Some(2), "{text}");
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("a.svelte holds code"), "{text}");
    let (code, text) = code_and_text(command(dir.path(), &["fmt"]));
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.svelte")).unwrap(),
        "<p class=\"a\">b</p>\n<input {1a} />\n"
    );
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(2), "{text}");
}

#[test]
fn check_fails_for_a_file_over_the_size_limit() {
    let big = big_script();
    check_fails_for(&[("big.js", &big)], "big.js", "over the 10 MiB limit");
}

#[test]
fn check_fails_for_a_parser_that_rasp_does_not_have() {
    let config = br#"{"overrides": [{"files": "*.html", "options": {"parser": "lwc"}}]}
"#;
    check_fails_for(
        &[(".prettierrc", config), ("page.html", b"<p>  a  </p>\n")],
        "page.html",
        "parser, which rasp does not support",
    );
}

#[test]
fn a_large_video_segment_named_ts_does_not_fail_the_check() {
    let dir = project();
    let mut packet = [0_u8; 188];
    packet[0] = 0x47;
    let video = packet.repeat(60_000);
    write(dir.path(), "segment.ts", &video);
    write(dir.path(), "short.ts", &packet.repeat(4));
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("short.ts"), "{text}");
}

#[test]
fn a_video_segment_of_a_camera_does_not_fail_the_check() {
    let dir = project();
    let mut packet = [0_u8; 192];
    packet[4] = 0x47;
    write(dir.path(), "clip.mts", &packet.repeat(8));
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_large_python_file_is_left_to_ruff() {
    let dir = project();
    write(dir.path(), "big.py", &b"needle = 1\n".repeat(1_100_000));
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");
}

fn piped(root: &Path, name: &str, input: &[u8]) -> (Option<i32>, String) {
    let mut check = command(root, &["fmt", "--check", "--stdin-filepath", name]);
    piped_text(&mut check, input)
}

fn piped_text(command: &mut Command, input: &[u8]) -> (Option<i32>, String) {
    use std::io::Write as _;
    let mut child = command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    (output.status.code(), printed(&output))
}

#[test]
fn check_of_piped_text_fails_when_it_was_not_checked() {
    let dir = project();
    let config = br#"{"overrides": [{"files": "*.html", "options": {"parser": "lwc"}}]}
"#;
    write(dir.path(), ".prettierrc", config);
    let (code, text) = piped(dir.path(), "latin.js", b"const a = '\xe9';\n");
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("latin.js: the file could not be read as UTF-8 text"),
        "{text}"
    );
    let (code, text) = piped(dir.path(), "page.html", b"<p>  a  </p>\n");
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("parser, which rasp does not support"),
        "{text}"
    );
    let (code, text) = piped(dir.path(), "view.htm", b"<p>a   b</p>\n<%! name %>\n");
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("holds template code"), "{text}");
    let (code, text) = piped(dir.path(), "fine.js", b"const b = 1;\n");
    assert_eq!(code, Some(0), "{text}");
}

#[cfg(unix)]
#[test]
fn check_of_piped_text_fails_when_its_formatter_never_settles() {
    let dir = project();
    let tools = tempfile::tempdir().unwrap();
    let formatter = fake_formatter::that_prints(tools.path(), "cat; echo '# more'");
    let mut run = command(dir.path(), &["fmt", "--check", "--stdin-filepath", "a.rb"]);
    _ = run
        .env(fake_formatter::VARIABLE, formatter)
        .stdin(std::process::Stdio::null());
    let (code, text) = code_and_text(run);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("still changes after 16 runs of its formatter"),
        "{text}"
    );
}

#[test]
fn a_file_that_its_own_formatter_leaves_out_does_not_fail_the_check() {
    let dir = project();
    write(
        dir.path(),
        ".editorconfig",
        b"[skipped.sh]\nignore = true\n",
    );
    write(dir.path(), "skipped.sh", b"echo  '\xe9'\n");
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");

    write(dir.path(), "checked.sh", b"echo  '\xe9'\n");
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("  checked.sh: "), "{text}");
    assert!(!text.contains("skipped.sh"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_formatter_that_keeps_the_layout_does_not_count_as_leaving_the_file_out() {
    let body = "input=$(cat)\n\
        case $input in *')))'*) exit 1 ;; esac\n\
        printf '%s\\n' \"$input\"";
    let dir = project();
    let tools = tempfile::tempdir().unwrap();
    write(dir.path(), "latin.rb", b"a  = 1 # \xe9\n");
    let mut run = command(dir.path(), &["fmt", "--check"]);
    _ = run.env(
        fake_formatter::VARIABLE,
        fake_formatter::that_prints(tools.path(), body),
    );
    let (code, text) = code_and_text(run);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("  latin.rb: "), "{text}");
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_that_the_project_leaves_out_does_not_fail_the_check() {
    use std::os::unix::fs::PermissionsExt as _;
    for (file, text) in [
        ("rasp.toml", "[files]\nexclude = [\"data\"]\n"),
        ("rasp.toml", "[files]\nexclude = [\"data/**\"]\n"),
        (".raspignore", "data/\n"),
        (".prettierignore", "data/\n"),
        (".gitignore", "data/\n"),
    ] {
        let dir = project();
        write(dir.path(), file, text.as_bytes());
        write(dir.path(), "data/inner.js", b"const a = 1;\n");
        let folder = dir.path().join("data");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (code, printed) = code_and_text(command(dir.path(), &["fmt", "--check"]));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(code, Some(0), "{file} {text:?}: {printed}");
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_in_an_ignore_file_of_the_formatter_does_not_fail_the_check() {
    use std::os::unix::fs::PermissionsExt as _;
    for (file, text, args) in [
        (".prettierignore", "/deep/data\n", &[][..]),
        (".prettierignore", "deep\n", &["deep"]),
        (".prettierignore", "deep\n", &["deep/data"]),
        (
            "own-ignore",
            "deep/data/\n",
            &["--ignore-path", "own-ignore"],
        ),
    ] {
        let dir = project();
        write(dir.path(), file, text.as_bytes());
        write(dir.path(), "deep/data/inner.js", b"const a = 1;\n");
        let folder = dir.path().join("deep/data");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        let args = [&["fmt", "--check"], args].concat();
        let (code, printed) = code_and_text(command(dir.path(), &args));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(code, Some(0), "{args:?} {text:?}: {printed}");
    }
}

#[test]
fn a_file_over_the_size_limit_fails_the_check_until_the_raspignore_leaves_it_out() {
    for name in ["big.js", "big.rs"] {
        let dir = project();
        write(dir.path(), name, &b"// a\n".repeat(2_200_000));
        let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
        assert_eq!(code, Some(2), "{name}: {text}");
        write(dir.path(), ".raspignore", name.as_bytes());
        let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
        assert_eq!(code, Some(0), "{name}: {text}");
    }
}

#[test]
fn a_large_file_that_the_config_leaves_out_does_not_fail_the_check() {
    let dir = project();
    write(
        dir.path(),
        "rasp.toml",
        b"[files]\nexclude = [\"big.js\"]\n",
    );
    write(dir.path(), "big.js", &big_script());
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");
}

#[cfg(unix)]
#[test]
fn check_fails_for_a_folder_and_a_file_that_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project();
    write(dir.path(), "locked/inner.js", b"const a = 1;\n");
    write(dir.path(), "secret.js", b"const a = 1;\n");
    let close = |rel: &str, mode: u32| {
        std::fs::set_permissions(dir.path().join(rel), std::fs::Permissions::from_mode(mode))
            .unwrap();
    };
    close("locked", 0o000);
    close("secret.js", 0o000);
    let readable = std::fs::File::open(dir.path().join("secret.js")).is_ok();
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    close("locked", 0o755);
    close("secret.js", 0o644);
    if readable {
        return;
    }
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("failed secret.js  "), "{text}");
    assert!(text.contains("failed locked  "), "{text}");
}

#[cfg(unix)]
fn with_tool(body: &str, config: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let dir = project();
    let tools = tempfile::tempdir().unwrap();
    write(dir.path(), "rasp.toml", config.as_bytes());
    write(dir.path(), "deploy.rb", b"a = 1\n");
    let mut command = command(dir.path(), args);
    _ = command.env(
        fake_formatter::VARIABLE,
        fake_formatter::that_prints(tools.path(), body),
    );
    let (code, text) = code_and_text(command);
    let script = std::fs::read_to_string(dir.path().join("deploy.rb")).unwrap();
    (code, text, script)
}

#[cfg(unix)]
#[test]
fn check_fails_for_a_file_whose_formatter_never_settles() {
    let body = "cat; echo '# more'";
    let (code, text, script) = with_tool(body, "", &["fmt", "--check"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("failed deploy.rb  the file still changes after 16 runs of its formatter"),
        "{text}"
    );
    assert_eq!(script, "a = 1\n");

    let (code, text, script) = with_tool(body, "", &["fmt"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("deploy.rb still changes after 16 runs"),
        "{text}"
    );
    assert_eq!(script, "a = 1\n");
}

#[cfg(unix)]
#[test]
fn a_formatter_that_spins_is_stopped_at_its_processor_time() {
    let (code, text, script) = with_tool(
        "while :; do :; done",
        "[limits]\ntimeout = 1\n",
        &["fmt", "--check"],
    );
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("failed deploy.rb  rubocop used more than 1s of processor time"),
        "{text}"
    );
    assert_eq!(script, "a = 1\n");
}

#[cfg(unix)]
#[test]
fn a_formatter_that_needs_long_because_it_waits_is_not_stopped() {
    let body = "round=0\n\
        while [ $round -lt 8 ]; do\n\
        i=0; while [ $i -lt 10000 ]; do i=$((i+1)); done\n\
        sleep 0.5; round=$((round+1))\n\
        done\n\
        cat";
    let started = std::time::Instant::now();
    let (code, text, _) = with_tool(body, "[limits]\ntimeout = 2\n", &["fmt", "--check"]);
    assert!(started.elapsed().as_secs() >= 3, "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[cfg(feature = "js")]
#[test]
fn a_file_that_the_formatter_config_leaves_out_does_not_fail_the_check() {
    let latin = b"const a = '\xe9';\n";
    for (config, text) in [
        ("biome.json", r#"{"files": {"includes": ["src/**"]}}"#),
        (".prettierignore", "old code/\n"),
    ] {
        let dir = project();
        write(dir.path(), config, format!("{text}\n").as_bytes());
        write(dir.path(), "old code/a.js", latin);
        let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
        assert_eq!(code, Some(0), "{config}: {text}");
        let (code, text) = piped(dir.path(), "old code/a.js", latin);
        assert_eq!(code, Some(0), "{config}: {text}");
        write(dir.path(), "src/a.js", latin);
        let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
        assert_eq!(code, Some(2), "{config}: {text}");
        assert!(text.contains("  src/a.js: "), "{config}: {text}");
        assert!(!text.contains("old code/a.js"), "{config}: {text}");
        let (code, text) = piped(dir.path(), "src/a.js", latin);
        assert_eq!(code, Some(2), "{config}: {text}");
    }
}

#[test]
fn a_check_that_could_not_read_a_file_tells_how_to_leave_it_out() {
    let dir = project();
    write(dir.path(), "latin.ts", b"const a = '\xe9';\n");
    let advice = "to leave a file out on purpose, add it to `exclude` under [files] in rasp.toml";
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(advice).count(), 1, "{text}");
    write(dir.path(), "a.md", b"# a\0\n");
    for args in [&["lint", "--strict", "a.md"][..], &["check", "--strict"]] {
        let (code, text) = code_and_text(command(dir.path(), args));
        assert_eq!(code, Some(2), "{args:?} {text}");
        assert_eq!(text.matches(advice).count(), 1, "{args:?} {text}");
    }
    let mut strict = command(dir.path(), &["fmt", "--strict", "--stdin-filepath", "b.ts"]);
    let (code, text) = piped_text(&mut strict, b"const a = '\xe9';\n");
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(advice).count(), 1, "{text}");
    std::fs::remove_file(dir.path().join("a.md")).unwrap();
    write(
        dir.path(),
        "rasp.toml",
        b"[files]\nexclude = [\"latin.ts\"]\n",
    );
    let (code, text) = code_and_text(command(dir.path(), &["fmt", "--check"]));
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains(advice), "{text}");
}
