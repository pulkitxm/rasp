#![cfg(feature = "php")]

use std::path::Path;
use std::process::{Command, Output};

const MESSY: &str = "<?php\n$a=array(1,2);\n";
const TIDY: &str = "<?php\n\n$a = array(1, 2);\n";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("USERPROFILE", root.join("home"))
        .env("RASP_CACHE_DIR", root.join("home/cache"))
        .env_remove("RASP_NO_CACHE")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn php_formats_without_the_mago_binary() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(read(dir.path(), "a.php"), TIDY);
    assert!(
        rasp(dir.path(), &["fmt", "--check", "a.php"])
            .status
            .success()
    );
}

#[test]
fn php_stays_as_it_is_when_its_formatter_is_off() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    write(dir.path(), "rasp.toml", "[fmt]\noff = [\"mago\"]\n");
    for args in [&["fmt", "."][..], &["fmt", "--check", "--strict", "a.php"]] {
        let output = rasp(dir.path(), args);
        let shown = text(&output);
        assert!(output.status.success(), "{args:?}: {shown}");
        assert!(shown.contains("1 file skipped"), "{args:?}: {shown}");
        assert_eq!(read(dir.path(), "a.php"), MESSY);
    }
}

#[test]
fn many_files_share_a_process() {
    let dir = tempfile::tempdir().unwrap();
    for at in 0..120 {
        write(dir.path(), &format!("{at}.php"), MESSY);
    }
    let timings = tempfile::NamedTempFile::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "."])
        .current_dir(dir.path())
        .env("HOME", dir.path().join("home"))
        .env("USERPROFILE", dir.path().join("home"))
        .env("RASP_TIMINGS", timings.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    for at in 0..120 {
        assert_eq!(read(dir.path(), &format!("{at}.php")), TIDY);
    }
    let runs = std::fs::read_to_string(timings.path())
        .unwrap()
        .lines()
        .filter(|line| line.contains(r#""kind":"tool""#))
        .count();
    assert!((1..=60).contains(&runs), "{runs} processes");
}

#[test]
fn a_changed_config_is_not_hidden_by_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nested = "<?php\n\nif ($a) {\n    b();\n}\n";
    write(root, "src/a.php", nested);
    let clean = || {
        rasp(root, &["fmt", "--check", "src/a.php"])
            .status
            .success()
    };
    assert!(clean());
    assert!(clean());
    write(root, "mago.yaml", "extends: shared\n");
    write(root, "shared/mago.json", "{}");
    assert!(clean());
    write(
        root,
        "shared/mago.json",
        "{\"formatter\": {\"tab-width\": 2}}",
    );
    assert!(!clean());
    write(root, "mago.toml", "[formatter]\ntab-width = 4\n");
    assert!(clean());
}

#[test]
fn deep_php_fails_alone() {
    let deep = [
        (
            "calls.php",
            format!(
                "<?php\n$a = {}1{};\n",
                "f(".repeat(50_000),
                ")".repeat(50_000)
            ),
        ),
        (
            "concat.php",
            format!("<?php\n$a = 1{};\n", " . 1".repeat(50_000)),
        ),
        (
            "arrays.php",
            format!(
                "<?php\n$a = {}{};\n",
                "[".repeat(50_000),
                "]".repeat(50_000)
            ),
        ),
        (
            "union.php",
            format!("<?php\nfunction f(int{} $a) {{}}\n", "|int".repeat(50_000)),
        ),
        ("not.php", format!("<?php\n$a = {}1;\n", "!".repeat(50_000))),
        (
            "blocks.php",
            format!("<?php\n{}{}\n", "{".repeat(50_000), "}".repeat(50_000)),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tidy.php", MESSY);
    for (rel, source) in &deep {
        write(dir.path(), rel, source);
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert_eq!(read(dir.path(), "tidy.php"), TIDY);
    for (rel, source) in &deep {
        assert!(shown.contains(rel), "{rel} is reported: {shown}");
        assert_eq!(read(dir.path(), rel), *source, "{rel} is left alone");
    }
}

#[test]
fn output_that_php_cannot_read_is_not_written() {
    let source = "<?php\nfunction a() {\n?>\n<p>\n\t<?php\n\t$b = <<<EOF\none\nEOF;\n}\n";
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", source);
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(text(&output).contains("mago would break this file"));
    assert_eq!(read(dir.path(), "a.php"), source);
}

#[test]
fn the_php_version_of_composer_decides_the_syntax() {
    let old = "<?php\n\n$a = (new Foo())->bar();\n";
    let new = "<?php\n\n$a = new Foo()->bar();\n";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let format = |php: &str| {
        write(root, "a.php", old);
        write(
            root,
            "composer.json",
            &format!("{{\"require\": {{\"php\": \"{php}\"}}}}"),
        );
        let output = rasp(root, &["fmt", "a.php"]);
        assert!(output.status.success(), "{}", text(&output));
        read(root, "a.php")
    };
    assert_eq!(format("^8.1"), old);
    assert_eq!(format("^8.4"), new);
    assert_eq!(format("^7.4 || ^8.4"), old);
    std::fs::remove_file(root.join("composer.json")).unwrap();
    write(root, "a.php", old);
    assert!(rasp(root, &["fmt", "--check", "a.php"]).status.success());
}

#[test]
fn many_symbols_in_text_are_not_nesting() {
    let dir = tempfile::tempdir().unwrap();
    let list = |line: &str, times: usize| {
        format!(
            "<?php\n\nreturn [\n{}];\n",
            format!("    {line},\n").repeat(times)
        )
    };
    for (rel, source) in [
        (
            "translations.php",
            list("'Where is it?' => 'Is it here?'", 9000),
        ),
        ("urls.php", list("'/x?a=1&b=2&c=3'", 3000)),
        ("faces.php", list("':('", 1100)),
        (
            "comments.php",
            format!("<?php\n\n{}$a = 1;\n", "// :(\n".repeat(1100)),
        ),
        (
            "page.php",
            format!(
                "<p>\n{}</p>\n<?php $a = 1; ?>\n",
                "a | b ( c\n".repeat(9000)
            ),
        ),
    ] {
        write(dir.path(), rel, &source);
        let output = rasp(dir.path(), &["fmt", rel]);
        assert!(output.status.success(), "{rel}: {}", text(&output));
    }
}

#[test]
fn code_that_mago_needs_too_much_memory_for_is_left_alone() {
    let shapes = [
        ("closure", "array_map(fn($x) => ", ", $b)"),
        ("array", "array_merge(['a' => ", "], $b)"),
        ("last", "f($a, $b, function () { return ", "; })"),
        ("chain", "$a->b(", ")->c()"),
    ];
    let nested = |(_, open, close): (&str, &str, &str), depth: usize| {
        format!(
            "<?php\n$r = {}1{};\n",
            open.repeat(depth),
            close.repeat(depth)
        )
    };
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "rasp.toml", "[limits]\nmemory = 400\n");
    for name in ["a.php", "with space/b.php", "z.php"] {
        write(dir.path(), name, MESSY);
    }
    write(dir.path(), "few.php", &nested(shapes[0], 5));
    for shape in shapes {
        let name = format!("many-{}.php", shape.0);
        write(dir.path(), &name, &nested(shape, 40));
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    for name in ["a.php", "with space/b.php", "z.php"] {
        assert_eq!(read(dir.path(), name), TIDY, "{shown}");
    }
    assert_ne!(read(dir.path(), "few.php"), nested(shapes[0], 5), "{shown}");
    let (chain, copied) = (shapes[3], &shapes[..3]);
    assert_ne!(read(dir.path(), "many-chain.php"), nested(chain, 40));
    assert!(!shown.contains("failed many-chain.php"), "{shown}");
    for shape in copied {
        let name = format!("many-{}.php", shape.0);
        assert_eq!(read(dir.path(), &name), nested(*shape, 40), "{name}");
        assert!(
            shown.contains(&format!(
                "failed {name}  mago's formatter used more than 400 MiB of memory"
            )),
            "{shown}"
        );
    }
}

#[test]
fn files_too_large_to_read_together_do_not_take_a_small_one_with_them() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "rasp.toml", "[limits]\nmemory = 200\n");
    let large = "<p>one line of a page</p>\n".repeat(320_000);
    let names: Vec<String> = (0..12).map(|at| format!("p{at:02}.php")).collect();
    for name in &names {
        write(dir.path(), name, &large);
    }
    write(dir.path(), "z.php", MESSY);
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(read(dir.path(), "z.php"), TIDY, "{shown}");
    for name in &names {
        assert!(read(dir.path(), name) == large, "{name} is unchanged");
    }
    let reported = |name: &String| shown.contains(&format!("failed {name}  mago's formatter"));
    let failed = names.iter().filter(|name| reported(name)).count();
    assert_eq!(
        output.status.code(),
        Some(if failed == 0 { 0 } else { 2 }),
        "{shown}"
    );
}

#[test]
fn a_file_that_takes_too_long_costs_the_others_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "rasp.toml", "[limits]\ntimeout = 3\n");
    let slow = format!("<?php\n$a = $b{};\n", " . $b".repeat(30_000));
    let names: Vec<String> = (0..60).map(|at| format!("f{at:02}.php")).collect();
    for name in &names {
        write(dir.path(), name, MESSY);
    }
    write(dir.path(), "f30-slow.php", &slow);
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    for name in &names {
        assert_eq!(read(dir.path(), name), TIDY, "{name}: {shown}");
    }
    assert!(read(dir.path(), "f30-slow.php") == slow, "{shown}");
    assert!(
        shown.contains(
            "failed f30-slow.php  mago's formatter used more than 3s of processor time; raise `[limits]`"
        ),
        "{shown}"
    );
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
}

#[test]
fn php_formats_without_a_folder_for_temporary_files() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .env("TMPDIR", dir.path().join("missing"))
        .output()
        .unwrap();
    assert_eq!(read(dir.path(), "a.php"), TIDY, "{}", text(&output));
}

#[test]
fn unusual_files_match_what_mago_makes_of_them() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "crlf.php", &MESSY.replace('\n', "\r\n"));
    write(dir.path(), "bom.php", &format!("\u{feff}{MESSY}"));
    write(dir.path(), "empty.php", "");
    write(
        dir.path(),
        "text.php",
        "<?php\n$a  =  'h\u{e9}llo \u{1f600}';\n",
    );
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(0), "{shown}");
    assert_eq!(read(dir.path(), "empty.php"), "");
    assert_eq!(
        read(dir.path(), "text.php"),
        "<?php\n\n$a = 'h\u{e9}llo \u{1f600}';\n"
    );
    let again = rasp(dir.path(), &["fmt", "--check", "."]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again));
    let Some(mago) = std::env::var_os("RASP_PARITY_MAGO") else {
        return;
    };
    for (name, source) in [
        ("crlf.php", MESSY.replace('\n', "\r\n")),
        ("bom.php", format!("\u{feff}{MESSY}")),
    ] {
        let official = tempfile::tempdir().unwrap();
        write(official.path(), name, &source);
        let ran = Command::new(&mago)
            .args(["fmt", name])
            .current_dir(official.path())
            .output()
            .unwrap();
        assert!(ran.status.success(), "{ran:?}");
        assert_eq!(
            read(dir.path(), name),
            read(official.path(), name),
            "{name}"
        );
    }
}

#[test]
fn a_broken_config_is_named() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", "<?php\necho 1;\n");
    write(dir.path(), "mago.toml", "bogus = 1\n");
    let run = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(run.status.code(), Some(2), "{}", text(&run));
    assert!(text(&run).contains("mago.toml"), "{}", text(&run));
}

#[test]
fn nested_blocks_with_many_calls_are_formatted() {
    let routes = |depth: usize, count: usize, open: &str, close: &str| {
        format!(
            "<?php\n{}{}{}\n",
            open.repeat(depth),
            "Route::get('a',[A::class,'b'])->name('c');\n".repeat(count),
            close.repeat(depth)
        )
    };
    let list = "'a'=>'b',\n".repeat(40_000);
    let files = [
        (
            "group.php",
            routes(
                5,
                300,
                "Route::group(['prefix'=>'a'],function(){\n",
                "});\n",
            ),
        ),
        (
            "tests.php",
            routes(5, 1000, "describe('a',function(){\n", "});\n"),
        ),
        (
            "html.php",
            routes(
                0,
                1,
                "",
                &format!(
                    "return {}{}{};",
                    "h('div',['class'=>'a'],[".repeat(9),
                    "h('p',['class'=>'a'],['text']),".repeat(100),
                    "])".repeat(9)
                ),
            ),
        ),
        (
            "names.php",
            routes(9, 300, "it('a'.$b,function(){\n", "});\n"),
        ),
        (
            "fields.php",
            format!(
                "<?php\n{}{}{};\n",
                "$a->add(Group::make('a',[".repeat(12),
                "Field::make('x')->label('b'),".repeat(60),
                "]))".repeat(12)
            ),
        ),
        ("list.php", format!("<?php\n$a=array_merge([{list}],$b);\n")),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (rel, source) in &files {
        write(dir.path(), rel, source);
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", text(&output));
    for (rel, source) in &files {
        assert_ne!(read(dir.path(), rel), *source, "{rel}");
    }
}

#[test]
fn a_built_in_type_is_written_in_lower_case() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a.php",
        "<?php\nfunction f(String $a): Void {}\n",
    );
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(output.status.success(), "{}", text(&output));
    let written = read(dir.path(), "a.php");
    assert!(written.contains("function f(string $a): void"), "{written}");
}

#[cfg(unix)]
#[test]
fn piped_php_does_not_need_a_large_stack() {
    let dir = tempfile::tempdir().unwrap();
    let source = format!("<?php\n$a={}1{};\n", "f(".repeat(400), ")".repeat(400));
    write(dir.path(), "a.php", &source);
    let output = Command::new("sh")
        .args([
            "-c",
            "ulimit -s 1024; exec \"$0\" fmt --stdin-filepath a.php < a.php",
        ])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("$a = f("));
}

#[test]
fn piped_php_may_name_a_folder_that_does_not_exist() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "new/deep/a.php"])
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env_remove("XDG_CONFIG_HOME")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(MESSY.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), TIDY);
}

#[test]
fn plain_calls_inside_each_other_are_formatted() {
    let source = format!("<?php\n$a={}1{};\n", "f(".repeat(200), ")".repeat(200));
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", &source);
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(output.status.success(), "{}", text(&output));
    assert!(read(dir.path(), "a.php").starts_with("<?php\n\n$a = f("));
}

#[test]
fn trees_just_below_the_limits_are_formatted() {
    let trees = [
        (
            "calls.php",
            format!("<?php\n$a={}1{};\n", "f(".repeat(400), ")".repeat(400)),
        ),
        (
            "chain.php",
            format!("<?php\n$a=$b{};\n", "->b()".repeat(1200)),
        ),
        (
            "concat.php",
            format!("<?php\n$a=1{};\n", " . 1".repeat(1600)),
        ),
        (
            "arrays.php",
            format!("<?php\n$a={}{};\n", "[".repeat(400), "]".repeat(400)),
        ),
        (
            "union.php",
            format!("<?php\nfunction f(int{} $a){{}}\n", "|A".repeat(1600)),
        ),
        (
            "blocks.php",
            format!("<?php\n{}{}\n", "{".repeat(400), "}".repeat(400)),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (rel, source) in &trees {
        write(dir.path(), rel, source);
        let output = rasp(dir.path(), &["fmt", rel]);
        assert!(output.status.success(), "{rel}: {}", text(&output));
        assert_ne!(read(dir.path(), rel), *source, "{rel}");
    }
}

#[test]
fn exit_gets_no_comma_that_old_php_refuses() {
    let long = "a word that is repeated until the line is too long, ".repeat(4);
    let source = format!("<?php\nif ($a) die('{long}' . $b);\nexit('{long}' . $b);\n");
    let dir = tempfile::tempdir().unwrap();
    let format = |php: &str| {
        write(dir.path(), "a.php", &source);
        write(dir.path(), "composer.json", php);
        let output = rasp(dir.path(), &["fmt", "a.php"]);
        assert!(output.status.success(), "{}", text(&output));
        assert!(
            rasp(dir.path(), &["fmt", "--check", "a.php"])
                .status
                .success()
        );
        read(dir.path(), "a.php")
    };
    let old = format("{\"require\": {\"php\": \"^8.3\"}}");
    assert_eq!(old.matches(". $b\n").count(), 2, "{old}");
    assert!(!old.contains(". $b,"), "{old}");
    let new = format("{\"require\": {\"php\": \"^8.4\"}}");
    assert_eq!(new.matches(". $b,\n").count(), 2, "{new}");
}

#[test]
fn a_string_with_windows_lines_is_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (rel, source) in [
        (
            "heredoc.php",
            "<?php\r\n$a = <<<EOF\r\none\r\ntwo\r\nEOF;\r\n",
        ),
        ("double.php", "<?php\r\n$a = \"one\r\n$b\";\r\n"),
    ] {
        write(root, rel, source);
        let output = rasp(root, &["fmt", rel]);
        assert_eq!(output.status.code(), Some(2), "{rel}: {}", text(&output));
        assert!(text(&output).contains("Windows line endings"), "{rel}");
        assert!(text(&output).contains(rel), "{rel}");
        assert_eq!(read(root, rel), source);
        assert_eq!(
            rasp(root, &["fmt", "--check", rel]).status.code(),
            Some(2),
            "{rel}"
        );
    }
    write(root, "page.php", "<p>\r\n<?php $a=1; ?>\r\n<b>\r\n</b>\r\n");
    let output = rasp(root, &["fmt", "page.php"]);
    assert!(output.status.success(), "{}", text(&output));
    write(
        root,
        "plain.php",
        "<?php\r\n$a = 'one\r\ntwo';\r\nb( );\r\n",
    );
    let output = rasp(root, &["fmt", "plain.php"]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(
        read(root, "plain.php"),
        "<?php\n\n$a = 'one\r\ntwo';\nb();\n"
    );
}

#[test]
fn unusual_files_keep_their_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (rel, source, wanted) in [
        ("empty.php", "", ""),
        (
            "bom.php",
            "\u{feff}<?php\n$a=1;\n",
            "\u{feff}<?php\n\n$a = 1;\n",
        ),
        ("a folder/no end.php", "<?php\n$a=1;", "<?php\n\n$a = 1;\n"),
        (
            "wide.php",
            "<?php\n$ünï=\"日本語 é\";\n",
            "<?php\n\n$ünï = '日本語 é';\n",
        ),
        ("text.php", "no code\n", "no code\n"),
        ("part.php", "no code", "no code"),
        (
            "link.php",
            "<?php $a=url(); ?>\nmain/<?=$a?>/page",
            "<?php $a = url(); ?>\nmain/<?= $a ?>/page",
        ),
    ] {
        write(root, rel, source);
        let output = rasp(root, &["fmt", rel]);
        assert!(output.status.success(), "{rel}: {}", text(&output));
        assert_eq!(read(root, rel), wanted, "{rel}");
    }
    let broken = "<?php\nif (\n";
    write(root, "broken.php", broken);
    let output = rasp(root, &["fmt", "--check", "broken.php"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output).contains("broken.php"));
    assert_eq!(read(root, "broken.php"), broken);
}

#[test]
fn code_that_mago_reads_wrong_is_not_changed() {
    let files = [
        ("order.php", "<?php\n$a=$b instanceof $c instanceof $d;\n"),
        ("power.php", "<?php\n$a=$b instanceof $c ** $d;\n"),
        ("number.php", "<?php\n(1.5)->a();\n"),
        ("exit.php", "<?php\n(exit)(1);\n"),
        ("isset.php", "<?php\n(isset($a))->b;\n"),
        ("empty.php", "<?php\n((empty($a)))::B;\n"),
        ("eval.php", "<?php\n(eval('return 1;'))('x');\n"),
        ("function.php", "<?php\n$a=(eval('1'))(...);\n"),
        ("method.php", "<?php\n$a=(eval('1'))->b(...);\n"),
        ("static.php", "<?php\n$a=(eval('1'))::b(...);\n"),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "ok.php",
        "<?php\n$a=($b instanceof $c) instanceof $d;(-1)->a();('a')->b();\n",
    );
    for (rel, source) in files {
        write(dir.path(), rel, source);
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    for (rel, source) in files {
        assert_eq!(read(dir.path(), rel), source, "{shown}");
        assert!(shown.contains(&format!("failed {rel}")), "{shown}");
    }
    assert!(read(dir.path(), "ok.php").contains("$a = ($b instanceof $c) instanceof $d;"));
}

#[test]
fn a_config_that_sorts_attributes_may_sort_those_of_constants() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "mago.toml",
        "[formatter]\nattributes-order = \"alphanumeric-ascending\"\n",
    );
    write(
        dir.path(),
        "a.php",
        "<?php\nclass X { #[Cc] #[A] public const A = 1; }\n",
    );
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(output.status.success(), "{}", text(&output));
    let written = read(dir.path(), "a.php");
    assert!(written.find("#[A]") < written.find("#[Cc]"), "{written}");
}

#[test]
fn a_variable_that_starts_with_another_letter_than_a_to_z_stays_in_its_string() {
    let source = "<?php\n$é  =  1;\necho \"a $é\";\n";
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", source);
    write(
        dir.path(),
        "b.php",
        "<?php\n$é  =  1;\necho \"a é $\", \"$größe {$é}\", 'a $é';\n",
    );
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("failed a.php"), "{shown}");
    assert_eq!(read(dir.path(), "a.php"), source, "{shown}");
    assert_eq!(
        read(dir.path(), "b.php"),
        "<?php\n\n$é = 1;\necho 'a é $', \"$größe {$é}\", 'a $é';\n",
        "{shown}"
    );
}

#[test]
fn a_constant_named_self_keeps_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "index.php",
        "<?php\ndefine('SELF', basename(__FILE__));\ndefine('PARENT', 'up');\necho 'Correct this file: '.SELF.PARENT;\n$name=[SELF=>PARENT];\nclass A extends B{function c(){return SELF::d().PARENT::e.SELF::$f;}}\n",
    );
    let output = rasp(root, &["fmt", "--no-cache", "."]);
    assert!(output.status.success(), "{}", text(&output));
    let written = read(root, "index.php");
    for kept in [
        "'Correct this file: ' . SELF . PARENT;",
        "[SELF => PARENT];",
        "return self::d() . parent::e . self::$f;",
    ] {
        assert!(written.contains(kept), "{kept}\n{written}");
    }
}

#[test]
fn a_variable_behind_a_backslash_stays_in_its_string_too() {
    let source = "<?php\n$é  =  1;\necho \"\\\"$é\\\"\";\n";
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", source);
    write(
        dir.path(),
        "b.php",
        "<?php\n$é  =  1;\necho \"\\$é\", \"\\\\$é\";\n",
    );
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("failed a.php"), "{shown}");
    assert_eq!(read(dir.path(), "a.php"), source, "{shown}");
    assert_eq!(
        read(dir.path(), "b.php"),
        "<?php\n\n$é = 1;\necho \"\\$é\", \"\\\\$é\";\n",
        "{shown}"
    );
}

#[test]
fn a_modifier_for_writing_may_have_any_case() {
    for modifier in ["Public(Set)", "Protected(Set)", "PRIVATE(SET)"] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "mago.toml", "php-version = \"8.5\"\n");
        let code = format!("<?php\nclass A {{ public {modifier} ?string $z; }}\n");
        write(dir.path(), "a.php", &code);
        let output = rasp(dir.path(), &["fmt", "a.php"]);
        assert!(output.status.success(), "{}", text(&output));
        let wanted = format!("public {} ?string $z;", modifier.to_lowercase());
        let now = read(dir.path(), "a.php");
        assert!(now.contains(&wanted), "{now}");
    }
}

#[test]
fn white_space_that_a_page_prints_at_its_end_stays() {
    let dir = tempfile::tempdir().unwrap();
    for source in [
        "<?php $greeting = \"Dear\"; ?>\n<?= $greeting ?> ",
        "<p>\n<?php echo 1; ?>\n  ",
        "main/page  ",
        "<?php\n\nnamespace App;\n\n$x = 1;\n?>\n<p>x</p>",
        "<?php\n\nnamespace App;\n\n$x = 1; ?><?= $x ?> ",
    ] {
        write(dir.path(), "a.php", source);
        let output = rasp(dir.path(), &["fmt", "a.php"]);
        assert!(output.status.success(), "{}", text(&output));
        let after = read(dir.path(), "a.php");
        let end = |text: &str| text[text.trim_end().len()..].to_owned();
        assert_eq!(end(&after), end(source), "{after}");
    }
}

#[test]
fn a_yield_keeps_the_parentheses_that_php_5_needs() {
    let dir = tempfile::tempdir().unwrap();
    let source = "<?php\n\nfunction all()\n{\n    $x = (yield 1);\n    return  $x;\n}\n";
    for (php, is_freed) in [("^5.5 || ^7.0", false), ("^7.0", true)] {
        let manifest = format!("{{\"require\": {{\"php\": \"{php}\"}}}}");
        write(dir.path(), "composer.json", &manifest);
        write(dir.path(), "a.php", source);
        let output = rasp(dir.path(), &["fmt", "a.php"]);
        let after = read(dir.path(), "a.php");
        assert_eq!(
            after.contains("= yield 1"),
            is_freed,
            "{php}: {}",
            text(&output)
        );
        assert!(is_freed || after == source, "{after}");
    }
}
