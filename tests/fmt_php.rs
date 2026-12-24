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
        .env("RASP_MAGO", root.join("missing"))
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
            "chain.php",
            format!("<?php\n$a{};\n", "->b()".repeat(50_000)),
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
fn arguments_that_mago_copies_without_end_fail_alone() {
    let shapes = [
        ("closure", "array_map(fn($x) => ", ", $b)"),
        ("array", "array_merge(['a' => ", "], $b)"),
        ("match", "f(match ($a) { 1 => ", " }, $b)"),
        ("class", "f(new class { public $a = ", "; }, $b)"),
        ("sum", "f([", "] + $c, $b)"),
        ("object", "f(new A([", "]), $b)"),
        ("call", "f(g([", "]), $b)"),
        ("block", "f(function () { return ", "; }, 1)"),
        ("last", "f(1, 2, function () { return ", "; })"),
        ("lines", "f(\"a\nb\", 2, [", "])"),
        ("only", "f(['a' => ", "] + $c)"),
        ("onlynew", "new A([", "] + $c)"),
        ("spread", "f(...[", "] + 1)"),
        ("named", "f(x: [", "] + $c)"),
        ("chain", "f(fn($x) => $a->b()->c()->d(", "))"),
        ("partial", "f(?, 1, function () { return ", "; })"),
        ("written", "f($a, g(\n$b, ", "))"),
        ("noted", "f(x: /* c */ [", "])"),
        ("coalesce", "($a->c(new class(", ") {}) ?? 1)"),
    ];
    let nested = |(_, open, close): (&str, &str, &str), depth: usize| {
        format!(
            "<?php\n$r = {}1{};\n",
            open.repeat(depth),
            close.repeat(depth)
        )
    };
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    for shape in shapes {
        write(
            dir.path(),
            &format!("few-{}.php", shape.0),
            &nested(shape, 6),
        );
        write(
            dir.path(),
            &format!("many-{}.php", shape.0),
            &nested(shape, 40),
        );
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    let refused = "too many calls inside closures and arrays of other calls to format";
    assert_eq!(shown.matches(refused).count(), shapes.len(), "{shown}");
    assert_eq!(read(dir.path(), "a.php"), TIDY);
    for shape in shapes {
        let few = read(dir.path(), &format!("few-{}.php", shape.0));
        assert_ne!(few, nested(shape, 6), "{shown}");
        let many = read(dir.path(), &format!("many-{}.php", shape.0));
        assert_eq!(many, nested(shape, 40));
    }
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
