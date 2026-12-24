use std::path::Path;
use std::process::Command;

struct Run {
    out: String,
}

fn check_fix(dir: &Path, strict: bool) -> Run {
    let preset = if strict { "preset = \"strict\"\n" } else { "" };
    std::fs::write(dir.join("rasp.toml"), preset).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix", "--format", "compact"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    Run {
        out: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

fn fixed(name: &str, text: &str, strict: bool) -> (String, Run) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(name), text).unwrap();
    let run = check_fix(dir.path(), strict);
    (std::fs::read_to_string(dir.path().join(name)).unwrap(), run)
}

fn changed_or_unreported(cases: &[(&str, &str)], strict: bool) -> Vec<String> {
    cases
        .iter()
        .filter_map(|(name, text)| {
            let (after, run) = fixed(name, text, strict);
            (after != *text || !run.out.contains(name)).then(|| {
                format!(
                    "{name}: {text:?}\n became {after:?}\n output: {}\n",
                    run.out
                )
            })
        })
        .collect()
}

#[test]
fn a_file_that_ends_inside_a_string_or_a_comment_is_only_reported() {
    let cases = [
        ("a.sql", "select 1;  \nselect 'x\n"),
        ("b.sql", "select 1;  \n/* x\n"),
        ("a.rb", "a = 1  \nb = \"x\n"),
        ("b.rb", "a = 1  \n=begin\nx\n"),
        ("c.rb", "a = 1  \nb = %q(x\n"),
        ("d.rb", "a = 1  \nb = \"#{x\n"),
        ("a.php", "<?php\n$a = 1;  \n/* x\n"),
        ("b.php", "<?php\n$a = 1;  \n$b = 'x\n"),
        ("c.php", "<?php\n$a = 1;  \n$b = <<<EOF\nx\n"),
        ("a.ps1", "$a = 1  \n<# x\n"),
        ("b.ps1", "$a = 1  \n$b = @\"\nx\n"),
        ("a.tf", "a = 1  \n/* x\n"),
        ("b.tf", "a = 1  \nb = <<EOF\nx\n"),
        ("a.nix", "{ a = 1;  \n  b = ''x\n"),
        ("b.nix", "{ a = 1;  \n  b = \"${x\n"),
        ("a.sh", "a=1  \necho \"x\n"),
        ("b.sh", "a=1  \necho 'x\n"),
        ("c.sh", "a=1  \nb=\"$(echo x\n"),
        ("d.sh", "a=1  \nb=${x:-y\n"),
        ("e.sh", "a=1  \ncat <<EOF\nx\n"),
        ("a.toml", "a = 1  \nb = \"\"\"x\n"),
        ("a.yaml", "a: 1  \nb: \"x\n"),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn a_file_the_reader_is_lost_in_keeps_its_line_ends_under_the_strict_preset() {
    let cases = [
        ("a.sql", "select 1;\r\nselect 'x\r\n\r\n\r\n"),
        ("a.rb", "a = 1\r\nb = \"x"),
        ("a.tf", "a = 1\r\n/* x\r\n\r\n\r\n"),
    ];
    let found = changed_or_unreported(&cases, true);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn every_reported_way_to_lose_the_reader_keeps_the_value() {
    let cases = [
        ("a.sql", "# don't\nSELECT 'x  \ny';\n"),
        ("b.sql", "/* a /* b */ it's */\nSELECT 'x  \ny';\n"),
        ("a.rb", "w = 10\nhalf = w /2\ns = \"a/b  \nc\"\n"),
        (
            "a.sh",
            "x=\"$(case $y in a) echo \"it's\";; esac)\"\nz='p  \nq'\n",
        ),
        ("a.nix", "let f'' = 1; in { a = ''\n  x  \n''; }\n"),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn a_space_that_keeps_a_heredoc_open_is_kept() {
    let cases = [
        ("a.sh", "cat << EOF\nx\nEOF \necho done\n"),
        ("b.sh", "cat << EOF\necho hi  \nEOF \n"),
        ("c.sh", "cat <<-1\n\tx\n\t1 \n"),
        ("d.sh", "cat <<EOF\nx\nEOF \necho done\n"),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn a_line_end_that_keeps_a_heredoc_open_is_kept() {
    let (after, run) = fixed("a.sh", "cat <<EOF\nx\nEOF\r\necho\nEOF\n", true);
    assert_eq!(after, "cat <<EOF\nx\nEOF\r\necho\nEOF\n", "{}", run.out);
    let (after, run) = fixed("b.sh", "cat <<EOF\r\nx\r\nEOF\r\necho\r\n", true);
    assert_eq!(after, "cat <<EOF\nx\r\nEOF\necho\n", "{}", run.out);
}

#[test]
fn a_makefile_keeps_the_spaces_of_every_value() {
    let cases = [
        ("Makefile", "FOO = bar  \nall:\n\techo \"[$(FOO)]\"\n"),
        ("a.mk", "all: FOO := bar  \n"),
        ("b.mk", "define A\ndefine B\nx\nendef\ny  \nendef\n"),
        ("c.mk", "define A\n\tendef\ny  \nendef\n"),
        (
            "d.mk",
            "override define A =\ndefine B\nendef\ny  \nendef # A\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn an_added_final_newline_is_the_one_the_file_uses() {
    for (name, text, expected) in [
        ("a.py", "a = 1\r\nb = 2", "a = 1\r\nb = 2\r\n"),
        ("a.rs", "fn a() {}\r\n// b", "fn a() {}\r\n// b\r\n"),
        ("b.py", "a = 1\nb = 2", "a = 1\nb = 2\n"),
    ] {
        let (after, run) = fixed(name, text, false);
        assert_eq!(after, expected, "{}", run.out);
    }
}

#[test]
fn a_batch_file_keeps_crlf_and_is_not_told_to_change_it() {
    for name in ["a.bat", "b.CMD"] {
        let text = "@echo off\r\necho hi\r\n";
        let (after, run) = fixed(name, text, true);
        assert_eq!(after, text);
        assert!(!run.out.contains("no-crlf"), "{}", run.out);
    }
}

#[test]
fn preformatted_text_is_kept_in_every_kind_of_template() {
    let pre = "<div>\n<pre>\n  a  \n</pre>\n</div>\n";
    let cdata = "<a>\n<![CDATA[\n a  \n]]>\n</a>\n";
    let cases: Vec<(String, &str)> = [
        "php",
        "blade.php",
        "phtml",
        "erb",
        "html.erb",
        "twig",
        "html.twig",
        "jinja",
        "jinja2",
        "j2",
        "hbs",
        "handlebars",
        "mustache",
        "cshtml",
        "razor",
        "njk",
        "liquid",
        "ejs",
        "html",
        "vue",
        "svelte",
        "astro",
    ]
    .iter()
    .flat_map(|ext| [(format!("a.{ext}"), pre), (format!("b.{ext}"), cdata)])
    .collect();
    let cases: Vec<(&str, &str)> = cases
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn a_closing_tag_inside_php_code_does_not_end_preformatted_text() {
    let cases = [
        (
            "a.php",
            "<div>\n<pre>\n<?= \"</pre>\" ?>  \nx  \n</pre>\n</div>\n",
        ),
        (
            "b.php",
            "<div>\n<textarea>\n<?php /* </textarea> */ ?>\nx  \n</textarea>\n</div>\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn every_fix_of_every_pass_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.py"), "a = 1\n   \n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("fixed 2 problems in 1 file"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.py")).unwrap(),
        "a = 1\n"
    );
}

#[test]
fn preformatted_text_survives_comments_attributes_styles_and_printed_tags() {
    let cases = [
        ("a.html", "<pre>\n<!-- </pre> -->\nx  \ny\n</pre>\n"),
        ("b.html", "<pre data-x=\"</pre>\">\nx  \ny\n</pre>\n"),
        (
            "c.html",
            "<textarea placeholder=\"</textarea>\">\nx  \ny\n</textarea>\n",
        ),
        ("d.html", "<listing>\nx  \ny\n</listing>\n"),
        (
            "e.html",
            "<div style=\"white-space: pre-wrap\">\nx  \ny\n</div>\n",
        ),
        (
            "f.vue",
            "<template>\n<p class=\"whitespace-pre\">\nx  \ny</p>\n</template>\n",
        ),
        (
            "a.php",
            "<?php echo \"<pre>\"; ?>\na  \nb\n<?php echo \"</pre>\"; ?>\n",
        ),
        ("b.php", "<a href=\"<?= \"x\" ?>  \ny\">z</a>\n"),
        (
            "c.php",
            "<?php echo file_get_contents(__FILE__); __halt_compiler /*x*/ ();\nx  \ny\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn text_that_a_client_or_a_directive_takes_as_it_is_does_not_mislead_the_reader() {
    let cases = [
        (
            "a.sql",
            "\\echo don't\nSELECT 'x  \ny';\n\\echo that's it\n",
        ),
        ("b.sql", "// don't\nSELECT 'x  \ny';\n// that's it\n"),
        (
            "c.sql",
            "SPOOL it's.log\nSELECT 'x  \ny';\nSPOOL it's.log\n",
        ),
        (
            "d.sql",
            "SELECT 1 AS [a]]'b];\nSELECT 'x  \ny';\nSELECT 1 AS [a]]'b];\n",
        ),
        ("e.sql", "BEGIN; COPY t FROM stdin;\nfoo   \n\\.\nCOMMIT;\n"),
        (
            "a.cs",
            "#region Routes under /api/*\nvar t = @\"\nx  \ny\";\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn shell_powershell_nix_make_ruby_and_hole_traps_keep_the_value() {
    let case = "x=\"$(if case $y in a) true;; esac; then echo \"it's\"; fi)\"\n";
    let twice = format!("{case}z='p  \nq'\n{case}");
    let heredoc = "x=\"$(cat <<EOF)\"\nit's\nEOF\n";
    let heredocs = format!("{heredoc}z='p  \nq'\n{heredoc}");
    let cases = [
        ("a.sh", twice.as_str()),
        ("b.sh", heredocs.as_str()),
        ("c.sh", "cat <<EOF\nx \\\nEOF\ny  \nEOF\n"),
        ("d.sh", "echo a\\ #\"a  \nb\"\n"),
        ("a.nix", "{ a = ''$${  \n''; b = ''}''; }\n"),
        ("a.tf", "a = \"$${\"\nb = <<E\nx  \nE\n"),
        ("a.ps1", "$x =#it's\n$z = 'x  \ny'\n$x =#it's\n"),
        ("b.ps1", "${it's} = 1\n$z = 'x  \ny'\n${it's} = 2\n"),
        ("c.ps1", "cmd --%\tit's\n$z = 'x  \ny'\ncmd --%\tit's\n"),
        ("a.mk", "FOO = a$(x #) b  \n"),
        ("a.rb", "y = ?\\M-\\C-\"\ns = \"p  \nq\"\nz = ?\\M-\\C-\"\n"),
        ("a.kt", "val a = \"\"\"${b // } \"\"\"\n}\nx  \ny\"\"\"\n"),
        (
            "a.swift",
            "let a = \"\"\"\n\\(b /* ) \"\"\" */)\nx  \ny\n\"\"\"\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn a_comment_opener_in_a_script_or_a_string_hides_no_preformatted_text() {
    let cases = [
        (
            "a.html",
            "<script>var a = \"<!--\";</script>\n<pre>\n  x  \n</pre>\n",
        ),
        ("b.html", "<a title=\"<!--\">t</a>\n<pre>\n  x  \n</pre>\n"),
        ("a.php", "<?php echo \"<!--\"; ?>\n<pre>\n  x  \n</pre>\n"),
        ("b.sh", "cat << EOF\nfoo  \n"),
        ("a.mk", "\tdefine A\ny  \nendef\n"),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn common_files_that_look_odd_are_still_fixed() {
    for (name, text, expected) in [
        (
            "a.sql",
            "select '[[:digit:]]', '[[1,2]]';  \n",
            "select '[[:digit:]]', '[[1,2]]';\n",
        ),
        (
            "b.sql",
            "create table t (\n  host varchar(9) default '',  \n  a int\n);\n",
            "create table t (\n  host varchar(9) default '',\n  a int\n);\n",
        ),
        (
            "a.ps1",
            "<# Gets the user's name #>\n$a = 1  \n",
            "<# Gets the user's name #>\n$a = 1\n",
        ),
        (
            "a.html",
            "<p>whitespace-preserving</p>  \n",
            "<p>whitespace-preserving</p>\n",
        ),
        (
            "b.py",
            "a = 1\r\nb = 2\r\nc = 3\nd = 4",
            "a = 1\r\nb = 2\r\nc = 3\nd = 4\r\n",
        ),
    ] {
        let (after, run) = fixed(name, text, false);
        assert_eq!(after, expected, "{name}: {}", run.out);
    }
}

#[test]
fn a_third_round_of_traps_keeps_the_value() {
    let cases = [
        ("a.ps1", "$a = '=#'; $x =#it's\n$z = 'x  \ny'\n$x =#it's\n"),
        (
            "b.ps1",
            "<# a =# ' #> $x =#it's\n$z = 'x  \ny'\n$x =#it's\n",
        ),
        ("a.mk", "ifdef HOME\n\tFOO =bar  \nendif\n"),
        ("b.mk", "define A\nfoo \\\nendef\ny  \nendef\n"),
        (
            "a.sh",
            "echo $$'a\\' >/dev/null\nz='p  \nq'\necho $$'a\\' >/dev/null\n",
        ),
    ];
    let found = changed_or_unreported(&cases, false);
    assert!(found.is_empty(), "{}", found.join(""));
}

#[test]
fn shifts_literals_and_notes_that_only_look_odd_are_still_fixed() {
    for (name, text) in [
        (
            "a.rb",
            "class Foo\n  class <<self\n  end\n  def chain\n    self\n  end\nend\ny = 1  \n",
        ),
        ("b.rb", "list<<item\n  item\ny = 1  \n"),
        ("c.rb", "KEY = ?\\C-x\ny = 1  \n"),
        ("a.sql", "-- rows are read from stdin\nselect 1;  \n"),
        (
            "a.vue",
            "<template>\n<p class=\"whitespace-pre-line\">a</p>  \n</template>\n",
        ),
    ] {
        let (after, run) = fixed(name, text, false);
        assert_eq!(after, text.replace("  \n", "\n"), "{name}: {}", run.out);
    }
}

#[test]
fn a_recipe_that_is_only_a_tab_keeps_the_tab() {
    let makefile =
        "dtbs/a.dtb: kernel.gz\n\t\nkernel.gz:\n\t@touch kernel.gz\n\t\n# note\n\nb:  \n\t \n";
    let expected =
        "dtbs/a.dtb: kernel.gz\n\t\nkernel.gz:\n\t@touch kernel.gz\n\n# note\n\nb:\n\t \n";
    assert_eq!(fixed("Makefile", makefile, false).0, expected);
}

#[test]
fn a_dollar_quote_with_any_tag_postgres_reads_keeps_its_spaces() {
    let sql = "SELECT $€$x  \ny$€$;\nSELECT $٣$x  \ny$٣$;\nSELECT 1;  \n";
    let expected = "SELECT $€$x  \ny$€$;\nSELECT $٣$x  \ny$٣$;\nSELECT 1;\n";
    assert_eq!(fixed("a.sql", sql, false).0, expected);
}

#[test]
fn a_dollar_inside_a_postgres_name_opens_no_quote() {
    let sql = "SELECT 1 AS a$$;\nSELECT $$x  \ny$$;\nSELECT 1 AS b$$;  \n";
    let expected = "SELECT 1 AS a$$;\nSELECT $$x  \ny$$;\nSELECT 1 AS b$$;\n";
    assert_eq!(fixed("a.sql", sql, false).0, expected);
}

#[test]
fn a_makefile_value_assigned_on_a_continuation_line_is_kept() {
    let makefile = "all: X \\\n= a  \nY \\\n  := b  \nall:  \n\t@echo \"$(X)\"\n";
    let expected = "all: X \\\n= a  \nY \\\n  := b  \nall:\n\t@echo \"$(X)\"\n";
    assert_eq!(fixed("Makefile", makefile, true).0, expected);
}

#[test]
fn a_shell_script_named_like_a_makefile_keeps_its_strings() {
    let script =
        "PKG_NAME=\"x\"  \n\npost_install() {\n  echo \"a  \nb\" > f\n  cat <<EOF\nc  \nEOF\n}\n";
    let expected =
        "PKG_NAME=\"x\"  \n\npost_install() {\n  echo \"a  \nb\" > f\n  cat <<EOF\nc  \nEOF\n}\n";
    assert_eq!(fixed("package.mk", script, true).0, expected);
    let options = "PKG_OPTS=\"-DA=1  \n -DB=2\"\nPKG_END=1  \n";
    let kept = fixed("package.mk", options, true).0;
    assert!(kept.starts_with("PKG_OPTS=\"-DA=1  \n -DB=2\""), "{kept}");
}
