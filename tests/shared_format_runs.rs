#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Tool {
    variable: &'static str,
    official: &'static str,
    ending: &'static str,
}

const SHFMT: Tool = Tool {
    variable: "RASP_SHFMT",
    official: "RASP_PARITY_SHFMT",
    ending: "sh",
};

const MAGO: Tool = Tool {
    variable: "RASP_MAGO",
    official: "RASP_PARITY_MAGO",
    ending: "php",
};

fn official(tool: &Tool) -> Option<PathBuf> {
    let found = std::env::var_os(tool.official).map(PathBuf::from);
    assert!(
        found.is_some() || std::env::var_os("CI").is_none(),
        "{} must point at the official tool in CI",
        tool.official
    );
    found
}

fn write(root: &Path, name: &str, text: impl AsRef<[u8]>) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, name: &str) -> String {
    String::from_utf8_lossy(&std::fs::read(root.join(name)).unwrap()).into_owned()
}

fn wrapper(folder: &Path, body: &str) -> PathBuf {
    let script = folder.join("tool");
    std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

fn counted(folder: &Path, tool: &Path) -> (PathBuf, PathBuf) {
    let log = folder.join("starts");
    let body = format!(
        "echo start >> '{}'\nexec '{}' \"$@\"",
        log.display(),
        tool.display()
    );
    (wrapper(folder, &body), log)
}

fn starts(log: &Path) -> usize {
    std::fs::read_to_string(log).unwrap().lines().count()
}

fn rasp(root: &Path, tool: &Tool, program: &Path, home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "--verbose"])
        .current_dir(root)
        .env(tool.variable, program)
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn shown(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn failures(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| line.starts_with("failed "))
        .map(str::to_owned)
        .collect();
    lines.sort();
    lines
}

fn formats_like_alone(tool: &Tool, settings: &[(&str, &str)], sources: &[(&str, &[u8])]) {
    let Some(program) = official(tool) else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let project = |chosen: &[(&str, &[u8])]| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (name, text) in settings {
            write(dir.path(), name, text);
        }
        for (name, text) in chosen {
            write(dir.path(), name, text);
        }
        dir
    };
    let together = project(sources);
    let told = failures(&shown(&rasp(together.path(), tool, &program, home.path())));
    let mut alone_told = Vec::new();
    let mut changed = 0;
    for (name, text) in sources {
        let alone = project(&[(name, text)]);
        let output = shown(&rasp(alone.path(), tool, &program, home.path()));
        let here = alone.path().canonicalize().unwrap().display().to_string();
        let there = together.path().canonicalize().unwrap();
        let there = there.display().to_string();
        alone_told.extend(
            failures(&output)
                .into_iter()
                .map(|line| line.replace(&here, &there)),
        );
        assert_eq!(
            read(together.path(), name),
            read(alone.path(), name),
            "{name}"
        );
        changed += usize::from(read(together.path(), name).as_bytes() != *text);
    }
    alone_told.sort();
    assert_eq!(told, alone_told);
    assert!(!told.is_empty(), "no file failed");
    assert!(changed > 2, "only {changed} files changed");
    let again = shown(&rasp(together.path(), tool, &program, home.path()));
    assert!(again.contains("formatted 0 files"), "{again}");
}

#[test]
fn scripts_formatted_together_come_out_as_they_do_alone() {
    formats_like_alone(
        &SHFMT,
        &[
            (
                ".editorconfig",
                "[*]\nindent_style = space\nindent_size = 3\n\n[skipped/**]\nignore = true\n",
            ),
            ("deep/.editorconfig", "[*.sh]\nindent_size = 5\n"),
            ("top/.editorconfig", "root = true\n"),
        ],
        &[
            ("a.sh", b"if  true\nthen echo a\nfi\n"),
            ("deep/a.sh", b"if  true\nthen echo a\nfi\n"),
            ("deep/er/b c.sh", b"if  true\nthen echo a\nfi\n"),
            ("top/a.sh", b"if  true\nthen echo a\nfi\n"),
            ("skipped/a.sh", b"if  true\nthen echo a\nfi\n"),
            ("-dash.sh", b"echo   a\n"),
            ("co:lon:1.sh", b"echo   a\n"),
            ("crlf.sh", b"echo   a\r\nif  true\r\nthen echo b\r\nfi\r\n"),
            ("mark.sh", b"\xef\xbb\xbfecho   a\n"),
            ("no-end.sh", b"echo   a"),
            ("empty.sh", b""),
            ("blank.sh", b"\n\n"),
            (
                "wide.sh",
                "echo   'r\u{e9}sum\u{e9} \u{1f600}'\n".as_bytes(),
            ),
            ("latin.sh", b"echo   'r\xe9sum\xe9'\n"),
            ("zsh.sh", b"#!/bin/zsh\nx=(1   2)\n"),
            ("posix.sh", b"#!/bin/sh\nx=(1   2)\n"),
            ("words.bash", b"x=(1   2)\n"),
            ("adds.bats", b"@test  'adds' {\ntrue\n}\n"),
            (
                "view.sh",
                b"#ifndef A\n#define A\nuniform  vec4 a;\n#endif\n",
            ),
            ("clean.sh", b"echo a\n"),
            ("broken.sh", b"if true\nfoo(\n"),
            ("deep/broken.sh", b"echo a\nfoo( }\n"),
            ("a.sh:3:b.sh", b"echo a\nfoo( }\n"),
        ],
    );
}

#[test]
fn php_files_formatted_together_come_out_as_they_do_alone() {
    let ugly = b"<?php\nfunction  f( $aaaaaa,$bbbbbbb ){ return   $aaaaaa+$bbbbbbb; }\n";
    formats_like_alone(
        &MAGO,
        &[
            ("composer.json", "{\"require\": {\"php\": \"^8.1\"}}"),
            ("old/composer.json", "{\"require\": {\"php\": \"^7.4\"}}"),
            ("set/base.toml", "[formatter]\nprint-width = 30\n"),
            (
                "set/mago.toml",
                "extends = \"base.toml\"\n[source]\npaths = [\"lib\"]\nexcludes = [\"out\"]\n[formatter]\ntab-width = 2\nexcludes = [\"lib/kept/**\"]\n",
            ),
            ("yaml/mago.yaml", "formatter:\n  tab-width: 8\n"),
        ],
        &[
            ("a.php", ugly),
            ("lib/b c.php", ugly),
            ("lib/it's.php", ugly),
            ("lib/-dash.php", ugly),
            ("old/a.php", ugly),
            ("set/a.php", ugly),
            ("set/lib/a.php", ugly),
            ("set/lib/kept/a.php", ugly),
            ("set/out/a.php", ugly),
            ("yaml/a.php", ugly),
            ("yaml/deep/a.php", ugly),
            ("crlf.php", b"<?php\r\necho   1;\r\n"),
            ("mark.php", b"\xef\xbb\xbf<?php\necho   1;\n"),
            ("no-end.php", b"<?php echo   1;"),
            ("empty.php", b""),
            (
                "page.php",
                b"<b>\n<?php  if( $a ): ?>\n  x\n<?php endif ?>\n</b>\n",
            ),
            (
                "wide.php",
                "<?php echo   'r\u{e9}sum\u{e9} \u{1f600}';\n".as_bytes(),
            ),
            ("latin.php", b"<?php echo   'r\xe9sum\xe9';\n"),
            ("clean.php", b"<?php\n\necho 1;\n"),
            ("broken.php", b"<?php function ( {{{"),
            ("set/broken.php", b"<?php\nclass {\n"),
        ],
    );
}

#[test]
fn excluded_php_files_stay_as_they_are_in_every_form() {
    let ugly = b"<?php\necho   1;\n";
    formats_like_alone(
        &MAGO,
        &[
            (
                "slash/mago.toml",
                "[source]\nexcludes = [\"gen/\", \"./one.php\"]\n",
            ),
            (
                "plain/mago.toml",
                "[formatter]\nexcludes = [\"gen\", \"./dot/**\"]\n",
            ),
            (
                "named/mago.toml",
                "[source]\nexcludes = [\"**/named/gen/*.php\"]\n",
            ),
            ("base/mago.toml", "extends = \"../plain/mago.toml\"\n"),
            ("glob/mago.toml", "[source]\nexcludes = [\"gen/**\"]\n"),
            (
                "kept/mago.toml",
                "[source]\npaths = [\"src\"]\nincludes = [\"lib\"]\n",
            ),
            (
                "tmp/mago.toml",
                "[source]\nexcludes = [\"**/other/**\", \"**/.*\"]\n",
            ),
        ],
        &[
            ("slash/gen/a.php", ugly),
            ("slash/one.php", ugly),
            ("slash/b.php", ugly),
            ("plain/gen/a.php", ugly),
            ("plain/dot/a.php", ugly),
            ("plain/b.php", ugly),
            ("named/gen/a.php", ugly),
            ("named/b.php", ugly),
            ("base/gen/a.php", ugly),
            ("base/b.php", ugly),
            ("tmp/a.php", ugly),
            ("tmp/b.php", ugly),
            ("tmp/other/b.php", ugly),
            ("glob/gen/a.php", ugly),
            ("glob/b.php", ugly),
            ("kept/src/a.php", ugly),
            ("kept/lib/a.php", ugly),
            ("kept/lib/b.php", ugly),
            ("broken.php", b"<?php function ( {{{"),
        ],
    );
}

#[test]
fn a_php_config_that_names_its_workspace_never_writes_to_it() {
    let Some(program) = official(&MAGO) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let workspace = format!("[source]\nworkspace = \"{}\"\n", root.display());
    write(&root, "named/mago.toml", &workspace);
    write(&root, "base.toml", &workspace);
    write(&root, "extended/mago.toml", "extends = \"../base.toml\"\n");
    let source = "<?php\nif($a){echo  1;}\n";
    let names = [
        "named/a.php",
        "named/b.php",
        "extended/a.php",
        "extended/b.php",
    ];
    for name in names {
        write(&root, name, source);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--check"])
        .current_dir(&root)
        .env(MAGO.variable, &program)
        .env("HOME", dir.path())
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap();
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    for name in names {
        assert!(text.contains(name), "{text}");
        assert_eq!(read(&root, name), source, "{name}");
    }
}

fn starts_for(tool: &Tool, broken: &str, source: &str) -> usize {
    let Some(program) = official(tool) else {
        return 0;
    };
    let dir = tempfile::tempdir().unwrap();
    let (script, log) = counted(dir.path(), &program);
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for n in 0..200 {
        let folder = format!("part{}", n % 20);
        write(&root, &format!("{folder}/{n}.{}", tool.ending), source);
    }
    write(&root, &format!("part3/broken.{}", tool.ending), broken);
    write(&root, "rasp.toml", "[fmt.shell]\nkeep_padding = true\n");
    let output = rasp(&root, tool, &script, dir.path());
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert_eq!(failures(&text).len(), 1, "{text}");
    assert!(text.contains("1 file could not be formatted"), "{text}");
    for n in 0..200 {
        let name = format!("part{}/{n}.{}", n % 20, tool.ending);
        assert_ne!(read(&root, &name), source, "{name}");
    }
    starts(&log)
}

#[test]
fn many_files_share_the_runs_of_a_formatter() {
    let shell = starts_for(&SHFMT, "foo( }\n", "if  a\nthen echo a\nfi\n");
    assert!(shell <= 60, "shfmt was started {shell} times");
    let php = starts_for(&MAGO, "<?php function ( {{{", "<?php\necho   1;\n");
    assert!(php <= 3, "mago was started {php} times");
}

#[test]
fn a_file_that_ends_its_formatter_costs_only_itself() {
    for (tool, source) in [(&SHFMT, "echo   a\n"), (&MAGO, "<?php\necho   1;\n")] {
        let Some(program) = official(tool) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("starts");
        let script = wrapper(
            dir.path(),
            &format!(
                "echo start >> '{}'\ncase \"$*\" in *deadly*) kill -9 $$ ;; esac\nexec '{}' \"$@\"",
                log.display(),
                program.display()
            ),
        );
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for n in 0..200 {
            write(&root, &format!("{n}.{}", tool.ending), source);
        }
        write(&root, &format!("deadly.{}", tool.ending), source);
        let output = rasp(&root, tool, &script, dir.path());
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{text}");
        assert_eq!(failures(&text).len(), 1, "{text}");
        assert!(text.contains("killed by signal 9"), "{text}");
        assert_eq!(read(&root, &format!("deadly.{}", tool.ending)), source);
        for n in 0..200 {
            let name = format!("{n}.{}", tool.ending);
            assert_ne!(read(&root, &name), source, "{name}");
        }
        let starts = starts(&log);
        assert!(starts <= 80, "started {starts} times");
    }
}

#[test]
fn a_php_config_that_cannot_be_read_fails_once() {
    let Some(program) = official(&MAGO) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let (script, log) = counted(dir.path(), &program);
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, "bad/mago.toml", "[formatter]\nno-such-key = 1\n");
    for n in 0..50 {
        write(&root, &format!("bad/{n}.php"), "<?php\necho   1;\n");
        write(&root, &format!("good/{n}.php"), "<?php\necho   1;\n");
    }
    let output = rasp(&root, &MAGO, &script, dir.path());
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    let failed = failures(&text);
    assert_eq!(failed.len(), 1, "{text}");
    assert!(failed[0].contains("bad/mago.toml"), "{text}");
    assert!(failed[0].contains("no-such-key"), "{text}");
    assert_eq!(read(&root, "bad/7.php"), "<?php\necho   1;\n");
    assert_eq!(read(&root, "good/7.php"), "<?php\n\necho 1;\n");
    let starts = starts(&log);
    assert!(starts <= 4, "mago was started {starts} times");
}
