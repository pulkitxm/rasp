use std::fmt::Write;
use std::path::Path;

use rasp_shell::{Config, LintOptions, lint};

fn plain(text: &str) -> String {
    text.replace('␍', "\r").replace('␉', "\t").replace('␠', " ")
}

fn ours(config: &str, script: &str) -> Result<Vec<String>, String> {
    let config = Config::read(&plain(config));
    let options = LintOptions {
        config: Some(&config),
        ..LintOptions::default()
    };
    let mut found: Vec<String> = lint(Path::new("script"), &plain(script), options)?
        .iter()
        .map(|found| {
            let origin = if found.in_config { "config " } else { "" };
            format!("{origin}{}@{}:{}", found.code, found.line, found.column)
        })
        .collect();
    found.sort();
    Ok(found)
}

#[test]
fn settings_change_the_findings_as_recorded() {
    let cases = include_str!("cases/config/settings.txt");
    let mut failures = String::new();
    for case in cases.split("%% config\n").skip(1) {
        let (config, rest) = case.split_once("%% script\n").expect("a script");
        let (script, want) = rest.split_once("%% findings\n").expect("findings");
        let want = Ok(want.lines().map(str::to_owned).collect());
        let got = ours(config, script);
        if got != want {
            writeln!(failures, "{config}{script}want {want:?}\ngot  {got:?}\n").unwrap();
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn the_nearest_configuration_comes_first() {
    let found = Config::candidates(
        Path::new("/a/b/script"),
        Some(Path::new("/home")),
        Some(Path::new("/home/.config")),
    );
    let want = [
        "/a/b/.shellcheckrc",
        "/a/b/shellcheckrc",
        "/a/.shellcheckrc",
        "/a/shellcheckrc",
        "/.shellcheckrc",
        "/shellcheckrc",
        "/home/.shellcheckrc",
        "/home/.config/shellcheckrc",
    ];
    assert_eq!(found, want.map(Path::new));
}
