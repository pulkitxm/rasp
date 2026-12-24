#![cfg(feature = "js")]

#[path = "support/reference.rs"]
mod reference;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use reference::official;

const SOURCE: &str = "<template>
	<div>
		<span><slot>{{ addedTo }}</slot></span>
		<span><b>{{ addedTo }}</b></span>
		<span><em>x</em></span>
		<span><slot>x</slot></span>
		<span><code>{{ a }}</code></span>
		<p><span>{{ a }}</span></p>
		<template #content><span>{{ badge.label }}</span></template>
		<em>{{ a }} <i>{{ unit }}</i></em>
		<span><Foo>{{ a }}</Foo></span>
	</div>
</template>
";

fn format_stdin(program: &Path, prefix: &[&str], text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", "nested.vue"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn elements_around_interpolated_elements_break_their_content() {
    let Some(prettier) = official("RASP_PARITY_PRETTIER", "prettier") else {
        return;
    };
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier, &[], SOURCE);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "prettier refused the source: {}",
        String::from_utf8_lossy(&expected.stderr)
    );
    let actual = format_stdin(&rasp, &["fmt"], SOURCE);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "rasp refused the source: {}",
        String::from_utf8_lossy(&actual.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&expected.stdout)
    );
}
