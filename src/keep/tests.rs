use std::path::Path;

use super::{Keep, Literals, Scope, Spans, damaged};

fn by_itself(rel: &str, text: &str) -> Option<Keep> {
    super::by_itself(&Scope::default(), rel, text)
}

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const BASE64: &str = "wJ4lrXUtnF3EMIqK7MDENGqbPx2RfiCYzEX4aMPLEK9EY";

#[test]
fn every_name_that_is_read_from_a_folder_is_notable() {
    for name in [
        "a.SHA256",
        "a.txt.asc",
        "a.sigstore.json",
        "a.sigstore",
        "SHA256SUMS",
        "sha256sums.txt",
        "checksums.txt",
        "b2sums",
        "manifest-md5.txt",
        "tagmanifest-sha256.txt",
        "Manifest",
        "PKGBUILD",
        "APKBUILD",
        "atlas.sum",
        ".cargo-checksum.json",
        "RECORD",
        "x-1.0.dist-info",
        ".git",
        "a.b2",
        "a.DIGESTS",
        "release.md5sum",
        "MD5SUM",
    ] {
        assert!(super::is_notable(name.as_bytes()), "{name}");
    }
    for name in [
        "a.py",
        "a",
        "a.json",
        "summary.md",
        "manifest.json",
        ".github",
        "a.averylongextension",
    ] {
        assert!(!super::is_notable(name.as_bytes()), "{name}");
    }
}

#[test]
fn a_long_run_of_hex_digits_is_found_anywhere() {
    for before in 0..70 {
        let text = |length: usize| format!("{}{}x", "-".repeat(before), "a".repeat(length));
        assert!(super::own_hash::holds_long_hex(&text(32)), "{before}");
        assert!(!super::own_hash::holds_long_hex(&text(31)), "{before}");
    }
    assert!(!super::own_hash::holds_long_hex(""));
}

#[test]
fn a_hash_counts_only_when_it_is_the_hash_of_the_file() {
    use sha2::Digest as _;

    let sha256 = |text: &str| crate::output::hex(&sha2::Sha256::digest(text));
    let sha512 = |text: &str| crate::output::hex(&sha2::Sha512::digest(text));
    let sha1 = |text: &str| crate::output::hex(&sha1::Sha1::digest(text));
    let md5 = |text: &str| crate::output::hex(&md5::Md5::digest(text));
    let body = "a = 1\nb = 2\n";
    let own = [
        format!("# sha256:\n# {}\n{body}", sha256(body)),
        format!("# SHA256 \u{2192} {}\n{body}", sha256(body)),
        format!("# checksum: {}\n{body}", sha256("a = 1\nb = 2")),
        format!("# Checksum:\r\n#   {}\r\na = 1\r\nb = 2\r\n", sha256(body)),
        format!("# hash: sha256:{}\n\n{body}", sha256(body)),
        format!("# md5: {}\n# more\n{body}", md5(body)),
        format!("# sha1: {}\n{body}", sha1(body).to_uppercase()),
        format!("# sha512: {}\n{body}", sha512(body)),
        format!("# top\n# md5: {}\n{body}", md5(&format!("# top\n{body}"))),
        format!("# md5: {}\n{body}", md5(&format!("# md5: \n{body}"))),
    ];
    for text in own {
        assert_eq!(by_itself("a.py", &text), Some(Keep::Hashed), "{text}");
        let changed = text.replace("b = 2", "b =  2");
        assert_eq!(by_itself("a.py", &changed), None, "{changed}");
    }
    for text in [
        format!("# Expected MD5: {}\na = 1\n", md5("")),
        format!("# checksum: {HEX}\na = 1\n"),
        format!("# commit hash: {}\na = 1\n", sha1("a")),
    ] {
        assert_eq!(by_itself("a.py", &text), None, "{text}");
    }
    let listed = format!("# a\n\n* SHA-256: {}\n", sha256("# a\n\n"));
    assert_eq!(by_itself("README.md", &listed), None);
}

#[test]
fn a_hash_of_a_generated_block_counts() {
    use base64::Engine as _;
    use md5::Digest as _;

    let block = "x=1\ny  = 2\n";
    let sha1 = crate::output::hex(&sha1::Sha1::digest(block));
    let digest = md5::Md5::digest(block);
    let md5 = crate::output::hex(&digest);
    let encoded = base64::engine::general_purpose::STANDARD.encode(digest);
    let (short, sum) = (sha1.split_at(16).0, encoded.split_at(10).0);
    let clinic = format!(
        "/*[clinic input]\na\n[clinic start generated code]*/\n{block}/*[clinic end generated code: output={short} input=a]*/\n"
    );
    let cog = |end: &str| format!("# [[[cog\n# a()\n# ]]]\n{block}# [[[end]]] ({end})\n");
    for (rel, text) in [
        ("a.c", clinic),
        ("a.py", cog(&format!("checksum: {md5}"))),
        ("a.py", cog(&format!("sum: {sum}"))),
    ] {
        for text in [text.clone(), text.replace('\n', "\r\n")] {
            assert_eq!(by_itself(rel, &text), Some(Keep::Hashed), "{text}");
            let changed = text.replace("y  =", "y =");
            assert_eq!(by_itself(rel, &changed), None, "{changed}");
        }
    }
    let empty = "/*[clinic input]\na\n[clinic start generated code]*/\n/*[clinic end generated code: output=da39a3ee5e6b4b0d input=a]*/\n";
    assert_eq!(by_itself("a.c", empty), None);
}

fn signed_source(before: &str, after: &str) -> String {
    use md5::Digest as _;

    let token = "<<SignedSource::*O*zOeWoEQle#+L!plEphiEmie@IsG>>";
    let hash = crate::output::hex(&md5::Md5::digest(format!("{before}{token}{after}")));
    format!("{before}SignedSource<<{hash}>>{after}")
}

#[test]
fn a_signed_source_counts_while_its_signature_is_right() {
    let text = signed_source("/**\n * @generated ", "\n */\nlet a;\n");
    assert_eq!(by_itself("a.js", &text), Some(Keep::Hashed));
    let stale = text.replace("let a", "let  a");
    assert_eq!(by_itself("a.js", &stale), Some(Keep::Generated));
}

#[test]
fn a_fix_over_several_words_finds_the_random_one() {
    let text = "old = \"wJ4lrXUtnFEMI/K7MDENG/bPxRfiCYzEXAMPLEKEY9f\"\n";
    let spans = Spans::find(text);
    assert!(spans.opaque(text, 0, text.len()));
    assert!(!spans.opaque(text, 0, 5));
}

#[test]
fn only_the_same_name_closes_an_element() {
    for text in [
        "<pre>\n<prefix>a</prefix>b  \n</pre>\n",
        "<textarea>\n</textareas>b  \n</textarea\n>\n",
    ] {
        let literals = Literals::find("a.html", text);
        let at = text.find("  \n").unwrap();
        assert!(literals.keeps_blank(text, at), "{text}");
    }
    let after = "<pre>a</pre >\n<p>  \n";
    assert!(!Literals::find("a.html", after).keeps_blank(after, after.find("  \n").unwrap()));
}

const VALUES: &[(&str, &str)] = &[
    ("php.conf", "fastcgi_param PHP_VALUE \"a=1  \n b=2\";\n"),
    ("csp.conf", "rewrite ^/it's$ /x;\nset $a \"b  \n  c\";\n"),
    ("nginx.conf", "server{\n  set $a \"b  \n  c\";\n}\n"),
    (
        "justfile",
        "a:\n    [ $# = 0 ]\n    cat <<EOF\n    Don't  \n    EOF\n",
    ),
    ("justfile", "a := '''\n  b  \n'''\n"),
    ("sub/Justfile", "a := \"\n  b  \n\"\n"),
    (
        "nginx.conf",
        "# don't\nlog_format main '$remote_addr  \n  $status';\n",
    ),
    ("site.conf", "server {\n  add_header A \"b  \n  c\";\n}\n"),
    (
        "a.jsx",
        "const a = <p>use ` here</p>;\nconst b = `y  \n`;\n",
    ),
    ("a.js", "if (x) /`/.test(y);\nconst z = `y  \n`;\n"),
    ("a.js", "const a = <b title=\"y  \n\" />;\n"),
    ("a.ts", "type A = `y  \n`;\nconst a = /`/;\n"),
    ("a.js", "let a: = `y  \n`;\n"),
    (
        "a.jsx",
        "const a = <p>use ` here</p>;\nconst b = `y  \n`;\nlet: = 1;\n",
    ),
    ("a.jsx", "const a = <b title=\"y  \n\" />;\nlet: = 1;\n"),
    ("a.vue", "<template>\n  <p>{{ `x  \n` }}</p>\n</template>\n"),
    ("a.svelte", "<p>{a({ b: `x  \n` })}</p>\n"),
    ("a.astro", "---\nlet a = {};\n---\n<p>{`x  \n`}</p>\n"),
    ("a.html", "<div title=\"v  \nw\"></div>\n"),
    ("a.html", "<div class=\"a\" data-a='v  \nw'></div>\n"),
    ("a.xml", "<a b=\"v  \nw\"/>\n"),
    ("a.ejs", "<%= a(`v  \nw`) %>\n"),
    ("a.html.erb", "<%= a \"v  \nw\" %>\n"),
    ("a.php", "<?php\n__halt_compiler();\nraw  \n"),
    ("a.php", "<?php\n__HALT_COMPILER ( ) ;raw  \n"),
    ("a.ex", "b = 'q  \n'\n"),
    (
        "a.kt",
        "val a = \"\"\"\n${b { \"\"\"\n  y  \n\"\"\" }}\n\"\"\"\n",
    ),
    ("a.py", "a = f\"\"\"{b(\"\"\"x  \n\"\"\")}\"\"\"\n"),
    ("a.html.erb", "<%= a <<~EOS\nx  \nEOS\n%>\n"),
    ("a.html.erb", "<img alt=\"<%= t(\"x\") %>  \n y\">\n"),
    ("a.html", "<a one-liner=\"a  \nb\"></a>\n"),
    ("a.html", "<a x-note=\"a  \nb\"></a>\n"),
    ("a.hbs", "{{f \"a  \nb\"}}\n"),
    ("a.twig", "{% set a = \"a  \nb\" %}\n"),
    (
        "a.astro",
        "\u{feff}---\nlet a = 1;\n---\n<p>{`x  \n`}</p>\n",
    ),
    ("a.vue", "<i18n lang=\"yaml\">\na: |\n  b  \n</i18n>\n"),
    (
        "a.vue",
        "<template>\n<p>{{ `<b>x  \n</b>` }}</p>\n</template>\n",
    ),
    ("a.html", "<a x-format=\"a  \nb\"></a>\n"),
    (
        "a.jsx",
        "const s = h.replace('class=\"', '');\nconst a = <b title=\"y  \n\" />;\n",
    ),
    ("a.jsx", "// class=\"\nconst a = <b title=\"y  \n\" />;\n"),
    ("a.jsx", "const a = <A d=\"a  \nb\"/>;\n"),
    ("a.jsx", "const a = <A title=/* c */\"a  \nb\" />;\n"),
    (
        "a.jsx",
        "const s = 'class=\"';\nconst a = <A title='a  \nb' />;\nlet: = 1;\n",
    ),
    ("a.cs", "var a = $\"{f(\"k\", @\"x  \n\")}\";\n"),
    ("a.cs", "var a = $@\"{f(\"x\", @\"y  \n\")}\";\n"),
    ("a.cs", "var a = @$\"\n{f(@\"y  \n\")}\";\n"),
    ("a.tf", "a = \"${b(\"}\", <<EOT\nx  \nEOT\n)}\"\n"),
    ("a.cs", "var a = $@\"{d[\"q\"]}x  \n\";\n"),
    (
        "a.cs",
        "var s = \"$\"; var a = $\"{f(\"k\", @\"y  \n\")}\";\n",
    ),
    ("a.cs", "var a = @$\"\"\"{f(\"x\", @\"y  \n\")}\"\" \";\n"),
    ("a.cs", "var a = $@\"{s.Trim('\"')}x  \ny\";\n"),
    ("a.cs", "var a = $\"{s.Trim('\"')}\" + @\"x  \ny\";\n"),
    ("a.cs", "var a = \"\"\"\"\nx \"\"\" y  \n\"\"\"\";\n"),
    ("a.cs", "#region /api/*\nvar a = @\"x  \ny\";\n#endregion\n"),
    ("a.tf", "a = \"${f(\"${g(\"}\")}\", <<EOT\nx  \nEOT\n)}\"\n"),
    ("a.xml", "<r><![CDATA[<br/>  \n<b>x</b>  \n]]></r>\n"),
    ("a.rss", "<r><![CDATA[<img src=\"a.png\"/>  \n]]></r>\n"),
    ("a.cs", "var a = $\"{f($\"{g(@\"y  \n\")}\")}\";\n"),
    ("a.jsx", "const a = <A title=/* a*b */\"x  \ny\" />;\n"),
    ("a.svelte", "<p>{a > `x {  \n b`}</p>\n"),
    (
        "a.vue",
        "<template>\n<textarea placeholder=\"a/>b\">x  \n</textarea>\n</template>\n",
    ),
    ("a.svelte", "<p>{`a  \nb` + '{'}</p>\n"),
    ("a.astro", "<A code={`if (a) {  \n b`} />\n"),
    ("a.svelte", "<p>{f(`${`a`}{  \nb`)}</p>\n"),
    ("a.ejs", "<script>\nlet a = `x  \ny`;\n</script>\n"),
    ("a.html.erb", "<%= a %(x  \ny) %>\n"),
    ("a.cs", "var a = $\"{f(@\"x  \n\")}\";\n"),
    ("a.cs", "var a = $$\"\"\"{{f(\"\"\"x  \n\"\"\")}}\"\"\";\n"),
    (
        "a.kt",
        "val a = \"\"\"${ \"}\" + \"\"\"x  \n\"\"\"}\"\"\"\n",
    ),
    ("a.py", "a = t\"\"\"{b(\"\"\"x  \n\"\"\")}\"\"\"\n"),
    ("a.tf", "a = \"%{ if b(<<EOT\nx  \nEOT\n) }c%{ endif }\"\n"),
    ("a.html", "<a x-forward=\"a  \nb\"></a>\n"),
    ("a.html", "<a onkeynote=\"a  \nb\"></a>\n"),
    ("a.kt", "val a = \"\"\"${\"\"\"x  \n\"\"\"}\"\"\"\n"),
    ("a.tf", "a = \"${b(<<EOT\nx  \nEOT\n)}\"\n"),
];

#[test]
fn a_value_over_several_lines_keeps_its_blanks_wherever_it_stands() {
    for (rel, text) in VALUES {
        for text in [(*text).to_owned(), text.replace('\n', "\r\n")] {
            let at = text.find("  \r").or_else(|| text.find("  \n")).unwrap();
            assert!(
                Literals::find(rel, &text).keeps_blank(&text, at),
                "{rel} {text}"
            );
        }
    }
}

fn harmless() -> Vec<(&'static str, String)> {
    let tick = '`';
    vec![
        ("a.js", format!("const b = {tick}y\n{tick};  \n")),
        (
            "a.vue",
            format!(
                "<script>\nfunction a() {{\n  let b = 1;  \n  return {tick}a{tick} + {tick}b{tick};\n}}\n</script>\n"
            ),
        ),
        (
            "a.vue",
            format!(
                "<template>\n  <p>{{{{ {tick}x{tick} }}}}</p>  \n  <p>{{{{ {tick}x{tick} }}}}</p>\n</template>\n"
            ),
        ),
        ("a.html", "<div class=\"a  \n b\"></div>\n".to_owned()),
        (
            "a.html",
            "<div title=\"v\"  \n id=\"w\"></div>\n".to_owned(),
        ),
        (
            "a.vue",
            "<template>\n  <p :a=\"b  \n + c\"></p>\n</template>\n".to_owned(),
        ),
        ("a.html.erb", "<% a \"b\" %>  \n<% c %>\n".to_owned()),
        ("a.php", "<?php\n$a = 1;  \n__halt_compiler();\n".to_owned()),
        ("a.ex", "b = 'q'  \nc = 'd'\n".to_owned()),
        (
            "a.html",
            "<p>Open with { now.</p>\n<p>` a</p>\n<p>b</p>  \n<p>`}</p>\n".to_owned(),
        ),
        (
            "a.html",
            "<?xml version=\"1.0\"?>\n<p>a  \nb</p>\n".to_owned(),
        ),
        (
            "a.html",
            "<a onclick=\"a()  \n\" x-data=\"b\"></a>\n".to_owned(),
        ),
        (
            "a.svelte",
            "<p>{ a</p>\n<p>` a</p>\n<p>b</p>  \n<p>`</p>\n".to_owned(),
        ),
        (
            "a.py",
            "a = f\"\"\"{{b}} {c}\nd\"\"\"\ne = 1  \n".to_owned(),
        ),
        (
            "a.vue",
            "<template>\n<i18n-t a=\"b\"></i18n-t>  \n</template>\n".to_owned(),
        ),
        (
            "a.html",
            "<a x-on:click.once=\"a()  \n\" onkeydown=\"b\"></a>\n".to_owned(),
        ),
        (
            "a.tf",
            "a = <<EOT\ncat > \"${b}/x\" <<EOF\nEOT\nc = 1  \n".to_owned(),
        ),
        ("a.tf", "a = \"${b}\" # a << b\nc = 1  \n".to_owned()),
        (
            "a.tf",
            "x = <<-EOT\n hi\n EOT \ny = 1  \nz = 2\n".to_owned(),
        ),
        (
            "a.vue",
            "<template>\n<textarea a=\"b\" />  \n</template>\n".to_owned(),
        ),
        ("a.svelte", "<a on:click=\"b()  \n\"></a>\n".to_owned()),
        (
            "a.vue",
            "<template>\n<textarea @input=\"a => b\" />\n<p>a</p>  \n</template>\n".to_owned(),
        ),
        (
            "a.vue",
            "<i18n src=\"a.json\" />  \n<template></template>\n".to_owned(),
        ),
        (
            "a.py",
            "a = f\"\"\"{x[0]:'>10}\n\"\"\"\nb = 1  \n".to_owned(),
        ),
        (
            "a.cs",
            "var a = $\"{b[\"c\"]}\" + @\"d\";  \nvar e = $@\"{{\";\n".to_owned(),
        ),
        (
            "a.cs",
            "var a = $\"{s.Trim('\"')}\";  \nvar b = $\"{c[\"d\"]}\";\n".to_owned(),
        ),
        (
            "a.cs",
            "// it's $\"{\nvar a = $\"{string.Join(\", \", b.Select(c => $\"'{c}'\"))}\";  \n"
                .to_owned(),
        ),
        (
            "a.swift",
            "let a = \"\"\"\n\\(b.joined(separator: \"(\"))\n\"\"\"\nlet b = 1  \n".to_owned(),
        ),
        ("a.py", "a = f\"\"\"\n{\"{\"}\n\"\"\"\nb = 1  \n".to_owned()),
        ("a.gradle", "a = '''echo ${b\n'''\nb = 1  \n".to_owned()),
        ("justfile", "# don't\na:\n    echo  \n".to_owned()),
        ("nginx.conf", "# don't\nserver {  \n}\n".to_owned()),
        ("app.conf", "motd = don't\nb = 1  \n".to_owned()),
        (
            "justfile",
            "a:\n    #!/usr/bin/env python3\n    x = 1 << shift\n    y = 1  \n".to_owned(),
        ),
        (
            "application.conf",
            "server {\n  // Don't raise\n  port = 1  \n}\n".to_owned(),
        ),
        (
            "lua.conf",
            "server {\n  -- don't cache\n  a b;  \n}\n".to_owned(),
        ),
        (
            "a.kt",
            "val a = \"\"\"${\"{\"}\n\"\"\"\nval b = 1  \n".to_owned(),
        ),
    ]
}

#[test]
fn a_blank_next_to_a_value_is_not_kept() {
    for (rel, text) in harmless() {
        let at = text.find("  \n").unwrap();
        assert!(
            !Literals::find(rel, &text).keeps_blank(&text, at),
            "{rel} {text}"
        );
    }
    for text in [
        "<?php\n// call __halt_compiler(); at the end\n$a = 1;  \n",
        "<?php\n$s = ';__halt_compiler();';\n$a = 1;  \n",
    ] {
        let at = text.find("  \n").unwrap();
        let literals = Literals::find("a.php", text);
        assert!(!literals.keeps_blank(text, at), "{text}");
    }
    let halted = "<?php\n__halt_compiler();raw";
    assert!(Literals::find("a.php", halted).keeps_end(halted));
}

#[cfg(feature = "js")]
#[test]
fn a_parsed_script_holds_only_the_text_of_its_templates() {
    for (rel, text) in [
        (
            "a.jsx",
            "const a = <p>use ` here</p>;  \nconst b = `y\n`;\n",
        ),
        ("a.js", "x = `a${b  \n}`;\n"),
        ("a.js", "x = `a\nb`;  \ny = `c\nd`;\n"),
    ] {
        let at = text.find("  \n").unwrap();
        assert!(!Literals::find(rel, text).keeps_blank(text, at), "{text}");
    }
}

#[test]
fn a_script_with_deep_code_is_read_without_a_crash() {
    const END: &str = "\nconst z = `y  \n`;\n";
    let long = 125_000;
    for (before, part, after) in [
        ("x = ", "a=>", "1;"),
        ("x = ", "a=", "1;"),
        ("x = ", "a?b:", "1;"),
        ("x = ", "a**", "1;"),
        ("x = ", "a??", "1;"),
        ("x = ", "()=>", "1;"),
        ("x = ", "async a=>", "1;"),
        ("x = ", "!", "1;"),
        ("x = ", "- ", "1;"),
        ("x = ", "new ", "A;"),
        ("x = ", "typeof ", "1;"),
        ("x = 1", "+1", ";"),
        ("x = a", ".b", ";"),
        ("x = a", "()", ";"),
        ("x = a", "?.b", ";"),
        ("x = a", "``", ";"),
        ("x = a", "\n  .b(c)", ";"),
        ("", "for(;;)\n", ";"),
        ("", "while(a)", ";"),
        ("", "if(a)", ";"),
        ("", "if(a);else ", ";"),
        ("", "do ", ";"),
        ("type A = ", "keyof ", "B;"),
        ("type A = ", "()=>", "B;"),
        ("type A = ", "a extends b?c:", "B;"),
        ("type A = ", "A<", "B;"),
        ("type A = B", "|C", ";"),
        ("type A = B", "[]", ";"),
        ("x = ", "(", ";"),
        ("x = ", "[", ";"),
        ("x = ", "{a:", ";"),
        ("x = ", "`${", ";"),
        ("x=`${", "(", "}`;"),
        ("x = ", "<a>", ";"),
    ] {
        for size in [long, 5_000, 2_900, 990] {
            let code = part.repeat(usize::div_euclid(size, part.len()));
            let text = format!("{before}{code}{after}{END}");
            let at = text.rfind("  \n").unwrap();
            for rel in ["a.js", "a.ts"] {
                assert!(
                    Literals::find(rel, &text).keeps_blank(&text, at),
                    "{rel} {part} {size}"
                );
            }
        }
    }
    let labels: Vec<String> = (0..15_000).map(|label| format!("a{label}")).collect();
    let labels = labels.join(":");
    let text = format!("{labels}:;{END}");
    let at = text.rfind("  \n").unwrap();
    assert!(Literals::find("a.js", &text).keeps_blank(&text, at));
}

#[test]
fn many_open_marks_in_a_page_are_read_once() {
    let work = |rel: &str, mark: &str, count: usize| {
        let text = format!("a = $\"{{{}", mark.repeat(count));
        _ = super::work::take();
        drop(Literals::find(rel, &text));
        super::work::take()
    };
    for mark in [
        "{",
        "<%",
        "{`",
        "=\"",
        " a=\"",
        "<script>",
        "{{",
        "{%",
        "<i18n",
        "\"${<<",
        " a=\"{{\"",
        " a=\"<%\"",
        " a=\"{{}}",
        "{{{%%}",
        " a=\"{{\"}}",
        "<textarea ",
        "$\"{",
        "=\"\n",
        "\\\"",
        "<textarea {</textarea>",
        "=/*",
        "=//",
        "//=\n",
        "$@\"{",
        "\"\"\"",
    ] {
        for rel in [
            "a.vue", "a.html", "a.erb", "a.svelte", "a.twig", "a.tf", "a.kt", "a.js", "a.cs",
        ] {
            let few = work(rel, mark, 5_000);
            let many = work(rel, mark, 20_000);
            assert!(many <= few * 5 + 1_000, "{rel} {mark}: {few} {many}");
        }
    }
}

#[test]
fn a_value_behind_many_comments_is_read_once() {
    for (mark, end) in [
        ("=/*", "*/\""),
        ("=//", "\n\""),
        ("=/*", "*/"),
        ("=//\n", "'"),
    ] {
        let work = |count: usize| {
            let filler = if end == "*/" { " " } else { "x" };
            let text = format!("{}{end}{}", mark.repeat(count), filler.repeat(count));
            _ = super::work::take();
            drop(Literals::find("a.js", &text));
            super::work::take()
        };
        let few = work(5_000);
        let many = work(20_000);
        assert!(few > 5_000, "{mark}: {few}");
        assert!(many <= few * 5 + 1_000, "{mark}: {few} {many}");
    }
}

#[test]
fn names_say_what_a_file_is() {
    for (rel, keep) in [
        ("a/key.pem", Keep::Key),
        ("deploy/known_hosts", Keep::Key),
        ("release/SHA256SUMS", Keep::Checksums),
        ("release/SHASUMS256.txt", Keep::Checksums),
        ("release/checksums.txt", Keep::Checksums),
        ("release/a.tar.gz.sha256", Keep::Checksums),
        ("a.tar.asc", Keep::Key),
        ("a.tar.minisig", Keep::Signed),
        ("mix.lock", Keep::Lock),
        (".env.production", Keep::Credentials),
        (".netrc", Keep::Credentials),
        ("fix.patch", Keep::Patch),
        ("mail/one.eml", Keep::Mail),
        ("out/a.golden", Keep::Recorded),
        ("tests/a.approved.txt", Keep::Recorded),
        ("src/__snapshots__/a.txt", Keep::Recorded),
        ("spec/cassettes/a.yml", Keep::Recorded),
        ("tests/golden/a.txt", Keep::Recorded),
        ("LICENSE", Keep::Licence),
        ("LICENSE-MIT", Keep::Licence),
        ("LICENSE.md", Keep::Licence),
        ("THIRD-PARTY-NOTICES", Keep::Licence),
        ("NOTICE", Keep::Licence),
        ("COPYING.LESSER", Keep::Licence),
        ("LICENSES/MIT.txt", Keep::Licence),
        ("db/V1_2__init.sql", Keep::Migration),
        (
            "prisma/migrations/20240101_init/migration.sql",
            Keep::Migration,
        ),
        ("migrations/0001_init.up.sql", Keep::Migration),
        ("conf/evolutions/default/1.sql", Keep::Migration),
        ("pkg/testdata/a.json", Keep::TestData),
        ("pkg/testdata/golden/a.go", Keep::TestData),
        (
            "internal/toml-test/tests/invalid/key/a.toml",
            Keep::TestData,
        ),
        ("test/valid/a.js", Keep::TestData),
        ("tests/data/a.txt", Keep::TestData),
        ("tests/spec.md", Keep::TestData),
        ("tests/files/stream.sql", Keep::TestData),
        ("tests/data/a.sql", Keep::TestData),
        ("test/normalizer_issue_files/E12.py", Keep::TestData),
        ("tests/basic/quotes.html", Keep::TestData),
        ("src/test/resources/a.xml", Keep::TestData),
        ("src/__snapshots__/a.html", Keep::Recorded),
        ("tests/expected/a.json", Keep::Recorded),
        (".env.json", Keep::Credentials),
    ] {
        let text = match keep {
            Keep::Licence => "a\n".to_owned(),
            Keep::Key => "-----BEGIN PGP SIGNATURE-----\n".to_owned(),
            _ => format!("{HEX}  x\n"),
        };
        assert_eq!(by_itself(rel, &text), Some(keep), "{rel}");
    }
}

#[test]
fn ordinary_files_are_not_kept() {
    for (rel, text) in [
        ("src/license.rs", "fn a() {}\n"),
        ("src/licenses.ts", "let a;\n"),
        ("src/checksum.go", "package a\n"),
        ("src/checksums.py", "a = 1\n"),
        ("src/golden/golden.go", "package golden\n"),
        ("src/snapshots/index.ts", "let a;\n"),
        (".env.example", "A=b\n"),
        ("views/list.sql", "select 1;\n"),
        ("docs/keys.md", "# Keys\n"),
        ("docs/generated.md", "This file is generated by hand.\n"),
        ("a.rs", "let mark = \"@generated\";\n"),
        ("a.yml", "a: ENC[x]\n"),
        (
            "README.md",
            "```yaml\nsops:\n  mac: ENC[AES256_GCM,data:a]\n```\n",
        ),
        ("a.nix", &format!("{{\n  sha256 = \"{HEX}\";\n}}\n")),
        ("notes.txt", "Subject: lunch\nNo mail.\n"),
        ("src/manifest.rs", "fn a() {}\n"),
        ("src/payment.received.ts", "let a;\n"),
        ("/fixtures/elsewhere/a.py", "a = 1\n"),
        ("a.py", &format!("a = {{\n    'md5': '{HEX}',\n}}\n")),
        (
            "requirements.in",
            &format!("a==1 \\\n    --hash=sha256:{HEX}\n"),
        ),
        ("a.py", &format!("# commit hash: {HEX}\na = 1\n")),
        ("src/__snapshots__/helpers.ts", "let a;\n"),
        ("src/cassettes/player.ts", "let a;\n"),
        ("tests/expected/helpers.py", "a = 1\n"),
        ("tests/golden/a.css", "a {}\n"),
        ("tests/data/loader.py", "a = 1\n"),
        ("src/issue_files/a.py", "a = 1\n"),
        ("tests/data/README.md", "# Data\n"),
        ("specs/plan.md", "# Plan\n"),
        ("tests/README.md", "# Tests\n"),
        ("data/tests.txt", "Notes.\n"),
        ("invalid/a.toml", "a = 1\n"),
        (
            "server/src/test/java/org/elasticsearch/snapshots/A.java",
            "class A {}\n",
        ),
        ("src/a.golden.ts", "let a;\n"),
        ("LICENSES/check.py", "a = 1\n"),
        (
            "scripts/update-checksums",
            &format!("#!/bin/sh\necho {HEX}  a > SHA256SUMS\n"),
        ),
        ("scripts/checksums", &format!("a=1\nb=2\nold={HEX}\nc=3\n")),
        ("src/notice.html", "<p>Hello</p>\n"),
        ("src/copyright.html", "<p>Copyright 2020 A</p>\n"),
        ("docs/licences.md", "# How licences work here\n"),
        ("scripts/a.expect", "spawn ssh\n"),
        (".env.ts", "export const a = 1;\n"),
        (".env.d.ts", "declare const a: 1;\n"),
        ("a.js", "// Do not modify state directly; call setState.\n"),
        ("b.py", "# Note: do not edit os.environ directly here\n"),
        ("c.js", "const id = '@generated-content'\n"),
        ("docs/change-license.md", "Choose the MIT License.\n"),
        (
            "docs/xmldsig.txt",
            "http://www.w3.org/2000/09/xmldsig# has <SignatureValue>.\n",
        ),
        (
            "tuf.schema.json",
            "{\"properties\": {\"signed\": {}, \"signatures\": {}, \"keyid\": {}}}\n",
        ),
        (
            "a.Tests.ps1",
            "$a = @\"\n# SIG # Begin signature block\n# MII\n# SIG # End signature block\n\"@\nTest $a\n",
        ),
        ("docs/immigration/2020_report.sql", "select 1;\n"),
        ("sql/migrations-guide/01_example_query.sql", "select 1;\n"),
        ("deploy/example.env", "A=1\n"),
        (".npmrc", "registry=https://registry.npmjs.org/\n"),
        ("README.md", "sops:\n  mac: ENC[AES256_GCM,data:x]\n"),
        ("docs/liquibase.md", "--liquibase formatted sql\n"),
        ("sbom.spdx.json", &format!("{{\"a\": \"{HEX}\"}}\n")),
        ("a.rs", "//! Checks the code generated by the backend.\n"),
        ("b.rs", "// Skip files that are marked with @generated\n"),
        ("c.rs", "// Tell whether this file is generated.\n"),
        ("d.go", "// lines is the code generated by the printer\n"),
        ("templates/email.verified.html", "<p>a</p>\n"),
        ("api/order.received.json", "{}\n"),
        ("e.json", "{\"signatures\": [], \"signed\": {\"a\": 1}}\n"),
        ("settings.env", "LOG_LEVEL=info\nPORT=80\n"),
        ("License-Server-Setup.rst", "Setup\n=====\n"),
        ("Copyright-Checks.txt", "How the check works.\n"),
        ("docs/testing/snapshots/intro.md", "# Snapshot testing\n"),
        ("tests/snapshots/README.md", "# Snapshots\n"),
        ("MANIFEST", "lib/A.pm\nREADME\n"),
        ("book/ch01.asc", "= Chapter\n"),
        ("lib/a.sig", "signature A = sig\nend\n"),
        ("a.hash", "x\n"),
        ("docs/License-Management.md", "# Managing licences\n"),
        ("docs/Notice-Periods.md", "# Notice periods\n"),
        (
            "a.ts",
            "const HEADER = '<!-- auto-generated by CI, do not edit manually -->';\n",
        ),
        (
            "README",
            "Apply this:\ndiff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-a\n+b\n",
        ),
        (
            "xmldsig.xsd",
            "<schema xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\">\n<element name=\"SignatureValue\" type=\"ds:SignatureValueType\"/>\n</schema>\n",
        ),
    ] {
        assert_eq!(by_itself(rel, text), None, "{rel}");
    }
}

#[test]
fn content_says_what_a_file_is() {
    let sops = "a: ENC[AES256_GCM,data:Zg==,iv:a,tag:b,type:str]\nsops:\n    mac: ENC[AES256_GCM,data:x,type:str]\n";
    let sums = format!("{HEX}  a.txt\n{HEX}  b.txt\n");
    let of_the_rest = {
        use sha2::Digest as _;
        crate::output::hex(&sha2::Sha256::digest("a: 1\n"))
    };
    let hashed = format!("# checksum: {of_the_rest}\na: 1\n");
    let signed_source = signed_source("/**\n * @generated ", "\n */\n");
    for (rel, text, keep) in [
        ("a.yaml", sops, Keep::Encrypted),
        (
            "a.json",
            "{\n\t\"a\": 1,\n\t\"sops\": {\n\t\t\"mac\": \"ENC[AES256_GCM,data:x]\"\n\t}\n}\n",
            Keep::Encrypted,
        ),
        (
            "a.conf",
            "a=1\nsops_mac=ENC[AES256_GCM,data:x]\n",
            Keep::Encrypted,
        ),
        (
            "a.yml",
            "$ANSIBLE_VAULT;1.1;AES256\n6162\n",
            Keep::Encrypted,
        ),
        ("a.bin.txt", "age-encryption.org/v1\n", Keep::Encrypted),
        (
            "a.yml",
            "---\n# note\n$ANSIBLE_VAULT;1.1;AES256\n6162\n",
            Keep::Encrypted,
        ),
        (
            "a.psd1",
            "version https://git-lfs.github.com/spec/v1\noid sha256:a\n",
            Keep::Pointer,
        ),
        (
            "Release",
            "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n",
            Keep::Signed,
        ),
        (
            "a.ps1",
            "Write-Host 1 \r\n\r\n# SIG # Begin signature block\r\n# MIIa\r\n# SIG # End signature block\r\n",
            Keep::Signed,
        ),
        (
            "a.vbs",
            "x = 1 \n'' SIG '' Begin signature block\n'' SIG '' MIIa\n",
            Keep::Signed,
        ),
        (
            "a.ps1xml",
            "<a/> \n<!-- SIG # Begin signature block -->\n<!-- MIIa -->\n",
            Keep::Signed,
        ),
        ("list", &sums, Keep::Checksums),
        ("a.yml", &hashed, Keep::Hashed),
        ("a.js", &signed_source, Keep::Hashed),
        (
            "a.go",
            "// Code generated by x. DO NOT EDIT.\n",
            Keep::Generated,
        ),
        (
            "tests/golden/a.yaml",
            "# This file is generated. Do not edit.\na: 1\n",
            Keep::Recorded,
        ),
        (
            "license.md",
            "Permission is hereby granted, free of charge\n",
            Keep::Licence,
        ),
        (
            "NOTICE.html",
            "<p>Licensed under the Apache License</p>\n",
            Keep::Licence,
        ),
        (
            "debian/patches/one",
            "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n",
            Keep::Patch,
        ),
        (
            "inbox/12",
            "From: a@b.c\nMessage-ID: <1>\n\nx\n",
            Keep::Mail,
        ),
    ] {
        assert_eq!(by_itself(rel, text), Some(keep), "{rel}");
    }
}

#[test]
fn a_file_named_beside_it_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    let listed = write("sub/a.txt", "a");
    let signed = write("b.txt", "b");
    let free = write("c.txt", "c");
    let spaced = write("sub/a (1) b.txt", "a");
    let tagged = write("d e.txt", "a");
    drop(write(
        "SHA256SUMS",
        &format!("{HEX}  ./sub/a.txt\r\n{HEX} *sub\\a (1) b.txt\nSHA256 (d e.txt) = {HEX}\n"),
    ));
    drop(write("b.txt.asc", "x"));
    let kept = |path: &Path| super::whole(&Scope::default(), path, "a.txt", "a");
    assert_eq!(kept(&listed), Some(Keep::Listed));
    assert_eq!(kept(&spaced), Some(Keep::Listed));
    assert_eq!(kept(&tagged), Some(Keep::Listed));
    assert_eq!(kept(&signed), Some(Keep::Signed));
    assert_eq!(kept(&free), None);
}

#[test]
fn encoded_text_is_found_and_words_are_not() {
    let opaque = |text: &str, word: &str| {
        let at = text.find(word).unwrap();
        Spans::find(text).opaque(text, at, at + word.len())
    };
    let sealed = |text: &str, word: &str| {
        let at = text.find(word).unwrap();
        Spans::find(text).sealed(at, at + word.len())
    };
    assert!(opaque(&format!("key = \"{BASE64}\""), "ENGqb"));
    assert!(opaque(
        "sha512-hCmlUAIlUiav8Xdqw3Io4LcpA1DOt7h3LSTAC4G6JGHFFaWz==",
        "Xdq"
    ));
    assert!(opaque(
        "0sg9f58l1jj88w6pdrfdpj5x9b1zrwszk84j81zvhg36whxxqsv5",
        "wszk"
    ));
    let wrapped = format!("{BASE64}\n  aGVsbG8=\nword\n");
    assert!(opaque(&wrapped, "aGVs"));
    assert!(!opaque(&wrapped, "word"));
    for text in [
        "aVeryLongIdentifierNameThatRecievesTwoThings2",
        "/usr/lib/python3/dist-packages/recieve/Abc12",
        "a_long_snake_case_name_that_recieves_10_things",
        "thequickbrownfoxrecievesthelazydogs",
    ] {
        assert!(!opaque(text, "ecieve"), "{text}");
    }
    assert!(sealed("a: ENC[AES256_GCM,data:teh,type:str]", "teh"));
    assert!(sealed(
        &format!("k: |\n  -----BEGIN X KEY-----\n  {BASE64}\n  teh\n  -----END X KEY-----\n"),
        "teh"
    ));
    assert!(sealed(
        &format!(
            "\"-----BEGIN X-----\\n\" +\n  \"{BASE64}\\n\" +\n  \"teh=\\n\" +\n  \"-----END X-----\""
        ),
        "teh="
    ));
    for text in [
        "a = \"-----BEGIN X KEY-----\"\nteh = 1\nb = \"-----END X KEY-----\"\n",
        "-----BEGIN X KEY-----\nteh\n-----END X KEY-----\n",
        "`-----BEGIN X-----` comes before teh word that ends in `-----END X-----`.\n",
    ] {
        assert!(!sealed(text, "teh"), "{text}");
    }
    let message = format!(
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: X\n\nteh\n-----BEGIN PGP SIGNATURE-----\n\n{BASE64}\n-----END PGP SIGNATURE-----\n"
    );
    assert!(!sealed(&message, "teh"));
    assert!(opaque(&message, "teh"));
    assert!(sealed(
        "a: !vault |\n  $ANSIBLE_VAULT;1.1;AES256\n  61626364\n  6162\nb: 1\n",
        "61626364"
    ));
    assert!(sealed("begin 644 a\n#TEH \n`\nend\n", "TEH"));
    assert!(sealed(
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.tehsignature",
        "teh"
    ));
    assert!(sealed(
        "$2b$10$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy",
        "Oickgx"
    ));
}

#[test]
fn a_fix_that_changes_sealed_text_is_noticed() {
    let key = "-----BEGIN X KEY-----";
    let end = "-----END X KEY-----";
    let before = format!("k: |\n    {key}\n    {BASE64}abc\n    {end}\n");
    assert_eq!(
        damaged(&before, &format!("k: |\n  {key}\n  {BASE64}abc\n  {end}\n")),
        None
    );
    assert!(damaged(&before, &format!("k: |\n  {key}\n  abd\n  {end}\n")).is_some());
    assert!(damaged(&before, "k: 1\n").is_some());
    assert_eq!(damaged("a\n", "b\n"), None);
}

fn keeps(rel: &str, text: &str) -> bool {
    let at = text.find('~').unwrap();
    let text = text.replace('~', "  ");
    Literals::find(rel, &text).keeps_blank(&text, at)
}

#[test]
fn blanks_that_are_part_of_a_value_are_kept() {
    for (rel, text) in [
        ("a.py", "x = \"\"\"a~\nb\"\"\"\n"),
        ("a.js", "x = `a~\n${b}`;\n"),
        ("a.js", "x = `${b}~\n`;\n"),
        ("a.go", "x := `a~\nb`\n"),
        ("a.rs", "let x = \"a~\nb\";\n"),
        ("A.java", "x = \"\"\"\n  say \"hi~\n  \"\"\";\n"),
        ("a.kt", "val x = \"\"\"it's~\n\"\"\"\n"),
        ("a.cs", "x = @\"a~\n\";\n"),
        ("a.sh", "cat <<EOF\na~\nEOF\n"),
        ("a.sh", "cat <<-'E F' <<B\na\nE F\nb~\nB\n"),
        ("a.sh", "awk '{\nprint }~\n'\n"),
        ("a.sh", "echo a \\~\necho b\n"),
        ("a.sh", "cat <<EOF\na\nEOF~\nb\nEOF\n"),
        ("a.xml", "<a>\nb\n~\nc</a>\n"),
        ("run", "#!/bin/sh\ncat <<EOF\na~\nEOF\n"),
        ("a.rb", "x = <<-E\n  a~\n  E\n"),
        ("a.rb", "x\n__END__\na~\n"),
        ("a.php", "<p>a~\n<?php echo 1;\n"),
        ("a.php", "<?php $a = 'b~\n';\n"),
        ("a.php", "<?php\n$a = <<<X\nb~\nX;\n"),
        ("a.tf", "x = <<EOT\na~\nEOT\n"),
        ("a.nix", "''\n  a~\n''\n"),
        ("a.sql", "insert into a values ('b~\nc');\n"),
        ("a.sql", "do $$ begin~\nend $$;\n"),
        ("a.toml", "a = '''b~\nc'''\n"),
        ("a.yml", "a: |\n  b~\n"),
        ("a.yml", "a: |\n  b\n  ~\n  c\n"),
        ("a.properties", "a=b~\n"),
        (".env.example", "A=b~\n"),
        ("Makefile", "A = b~\nall:\n"),
        ("Makefile", "define X\na~\nendef\n"),
        ("Makefile.am", "SUBDIRS += tests~\n"),
        ("a.zig", "const a =\n  \\\\ b~\n;\n"),
        ("a.lua", "x = [[a~\n]]\n"),
        ("a.cs", "s = @\"select \"\"N\"\"~\nfrom\";\n"),
        ("a.sql", "COPY t (a, b) FROM stdin;\n2~\n\\.\n"),
        ("a.sql", "create function f() as $body$ a~\n$body$;\n"),
        ("a.go", "var a = `\\`\nvar b = `one~\ntwo`\n"),
        ("a.yml", "a:\n  !Sub |\n  one~\n  two\n"),
        ("a.yml", "--- |\none~\ntwo\n"),
        ("a.rb", "x = %(a~\nb)\n"),
        ("a.rb", "x = %q{a {b}~\nb}\n"),
        ("a.rb", "x = /'/\ny = 'a~\nb'\n"),
        ("a.pl", "s/'//g;\nmy $x = q{a~\nb};\n"),
        (
            "a.sh",
            "IFS=$'\\n'\nT=$'\\t'\nx='one~\ntwo'\n# don't stop\n",
        ),
        ("a.sh", "printf %s \"$(printf \"one~\ntwo\")\"\n"),
        ("a.sh", "x=\"$(cat <<EOF\na~\nb\nEOF\n)\"\n"),
        ("a.sh", "cat <<'---'\na~\n---\n"),
        ("a.sh", "X=\"$(case $1 in b) printf \"k~\nz\";; esac)\"\n"),
        (
            "a.sh",
            "X=\"$(case $1 in (b) case c in c) x;; esac;; esac; echo \"k~\nz\")\"\n",
        ),
        ("a.sh", "X=\"$(echo case esac \"k~\nz\")\"\n"),
        ("a.sh", "X=\"`echo \"k~\nz\"`\"\n"),
        ("a.sh", "cat <<-EOF\n  EOF\n\ta~\n\tEOF\n"),
        ("script/build", "#!/usr/bin/env bash\nx='a~\nb'\n"),
        ("Jenkinsfile", "sh '''a~\nb'''\n"),
        (
            "a.gradle",
            "exclude 'META-INF/*.txt'\nx = '''one~\ntwo'''\n",
        ),
        ("a.inc", "<?php\n$x = 'one~\ntwo';\n"),
        ("a.html", "<script>\nlet a = `b~\n`;\n</script>\n"),
        ("a.cpp", "x = R\"(\")\";\ny = R\"x(a~\nb)x\";\n"),
        ("a.toml", "a = '''\\'''\nb = '''c~\nd'''\n"),
        ("a.nix", "a = ''b ''${c}~\nd'';\n"),
        ("a.ps1", "$a = \"`\"b~\nc\"\n"),
        ("a.ex", "a = \"b~\nc\"\n"),
        (
            "a.nix",
            "{ a }:\n{\n  x = ''\n    ${if a then ''\n      foo~\n    '' else \"\"}\n  '';\n}\n",
        ),
        ("a.rb", "q = foo(b: /# c~\n  d/)\np q\n"),
        ("a.rb", "x = \"#{<<-\"begin;\"}\"\n  foo~\nbegin;\n"),
        ("a.rb", "x = <<-EOH.freeze\n  foo~\n  EOH\n"),
        ("a.rb", "x =\n  / a~\n  b/x\n"),
        ("a.rb", "x = / a~\n  b/x\n"),
        ("a.cr", "x = <<-EOS\n  foo~\n  bar\n  EOS\n"),
        ("a.groovy", "def x = $/\nfoo~\nbar/$\n"),
        ("a.lua", "x = [=====[\nfoo~\n]=====]\n"),
        ("a.ml", "let x = {sql|\nfoo~\n|sql}\n"),
        ("a.hs", "x = [r|\nfoo~\n|]\n"),
        ("a.rkt", "(define x #<<EOF\nfoo~\nEOF\n)\n"),
        ("a.tcl", "set x {\nfoo~\n}\n"),
        ("configure.ac", "cat > x <<EOF\nfoo~\nEOF\n"),
        ("a.spec", "cat > x <<EOF\nfoo~\nEOF\n"),
        ("a.sql", "SELECT 'it\\'s~\nx';\n"),
        ("a.r", "x <- \"a~\nb\"\n"),
        ("a.vb", "x = \"a \"\"b~\nc\"\n"),
        ("a.t", "Test:\n\n  $ echo a\n  a~\n"),
        (
            "a.pl",
            "my %h = (a => /\"/);\nmy $x = \"a~\nb\n\";\nmy %k = (b => /\"/);\n",
        ),
        (
            "a.rb",
            "H = {\n  :s => /\"/,\n}\nX = \"a~\nb\n\"\nY = { :t => /\"/ }\n",
        ),
        ("a.pl", "print <<\"\";\na~\n\nfoo();\n"),
        ("a.groovy", "def x = /a~\nb/\n"),
        ("justfile.just", "x := 'a~\nb'\n"),
        ("a.r", "x <- R\"(a \"~\nb)\"\n"),
        ("a.rb", "def a\n  / # b~\n    c/x\nend\n"),
        ("a.ts", "a = `b~\n`;\n"),
        ("a.ts", "a = '\\\nb~\\\n';\n"),
        ("a.xsl", "<xsl:text>~\n</xsl:text>\n"),
        ("a.clj", "(def a \"b~\nc\")\n"),
        ("a.html", "<pre>\na~\n</pre>\n"),
        ("a.vue", "<template>\n<pre>\na~\n</pre>\n</template>\n"),
        ("a.svelte", "<pre>\na~\n</pre>\n"),
        ("a.astro", "<pre>\na~\n</pre>\n"),
        ("a.xml", "<?xml version=\"1.0\"?>\n<a>b~\n</a>\n"),
        ("nginx.conf.j2", "a {{ b }}~\n"),
        ("a.unknown", "a~\n"),
    ] {
        assert!(keeps(rel, text), "{rel}: {text}");
    }
}

#[test]
fn blanks_that_mean_nothing_are_not_kept() {
    for (rel, text) in [
        ("a.go", "a = []rune{'\u{e9}','`'}~\n"),
        ("a.go", "a = []rune{'\\x27','`', '\\U0001F600','`'}~\n"),
        ("a.java", "a = '\\'' + '\\u0027' + '\"';~\n"),
        (
            "a.go",
            "var a = '`'~\nvar b = \"`\" // `\n/* ` */\nvar c = `\\`\n",
        ),
        ("a.py", "x = \"\"\"a\"\"\"~\n"),
        ("a.py", "x = 1  # it's~\n"),
        ("a.js", "x = 1;~\n"),
        ("a.sh", "cat <<EOF\na\nEOF\necho~\n"),
        ("a.sh", "# don't~\necho\n"),
        (
            "a.rb",
            "x = 1~\nclass << self\n  def b\n    self\n  end\nend\n",
        ),
        ("a.rb", "x = 1~\nout << item\nputs(\n  item\n)\n"),
        ("a.rb", "x = 1~\n__END__\ndon't\n"),
        ("a.pl", "x();~\nmap { m,/, ? $_ : \"a\" } @a;\ns,a',b,;\n"),
        ("a.pl", "#!/usr/bin/perl\nx();~\n$x = $#a; # don't\n"),
        ("run", "#!/usr/bin/env perl\nx();~\ns/'//;\n"),
        (
            "a.awk",
            "#!/usr/bin/awk -f\n# don't\n{ x = 1 }~\n/\"/ { x }\n",
        ),
        ("a.pl", "x();~\npackage Erd\u{151}s::Number;\n"),
        ("a.rb", "x = { \"dq\" => /\"/ }~\n"),
        ("a.pl", "my %h = (a => /x/, b => /\\s+/);~\n"),
        ("a.pl", "my @b = map {s/\\s+$//; $_} @a;~\nmy $z = $h{s};\n"),
        (
            "a.gradle",
            "def a = s.replaceAll(/x$/, \"\")~\ndef b = s ==~ /.*\"-rc$/\n",
        ),
        ("a.rb", "x = $' + $\"~\n"),
        ("a.sh", "x=\"$(grep -c in case)\"\necho~\n"),
        ("a.jl", "x = 1~\n#= a \" =#\n"),
        ("a.pl", "x();~\n__END__\ndon't\n"),
        ("a.rb", "x = 1~\ns.gsub /\"/, \"\"\n"),
        ("a.rb", "x = 1~\nc = ?\"\n"),
        ("a.pl", "my $x = 1;~\nmy $y = \\\"a\";\n"),
        ("a.pl", "my $x = 1;~\nmy @a = grep /'/, @b;\n"),
        ("a.tf", "x = 1~\ny = <<EOT\n  a\n  EOT\n"),
        ("a.R", "x <- 1~\ny[1] <- 2\n"),
        ("a.sql", "SELECT 1;~\nSELECT 'it\\'s';\n"),
        ("a.sql", "SELECT 1;~\n# don't\nSELECT 'C:\\';\n"),
        ("a.awk", "BEGIN { x = 1 }~\n/\"/ { print }\n"),
        (
            "a.ps1",
            "$x = 1~\n$y = \"$($d -replace \"(\\\\|')\", \"b\")\"\n",
        ),
        ("a.vb", "Dim x = 1~\nDim p = \"C:\\\"\n"),
        ("a.erl", "f() -> 1.~\ng() -> $\".\n"),
        ("a.hs", "y = 1~\nx = [r|foo|]\n-- a 5\" disk\n"),
        ("a.cr", "x = 1~\n# a 5\" disk\n"),
        ("a.lua", "x = 1~\n--[[ don't\n\" ]]\ny = 'a'\n"),
        ("a.cmake", "set(x 1)~\n#[[ a \" ]]\nset(y \"a\")\n"),
        ("a.sh", "IFS=$'\\n'\necho~\n"),
        ("a.sh", "grep x <<< \"hello\"\necho~\n"),
        ("a.sh", "x=$((1 << N))\necho~\n"),
        ("a.sh", "x=\"$(cat <<EOF\na\nEOF\n)\"\necho~\n"),
        ("a.pl", "for (@a) { s/'//g; }\ngo();~\n"),
        ("a.pl", "=pod\n\ndon't\n\n=cut\n\ngo();~\n"),
        ("a.pl", "$x{q} = $#y;\ngo();~\n"),
        ("a.rb", "a = b % (c)\nd = 'e'~\n"),
        ("a.sh", "echo $#~\n"),
        ("a.rb", "x << y~\n"),
        ("a.rb", "x << \"y\"~\nz\n"),
        ("a.c", "char a = '\"';~\n"),
        ("a.php", "<?php\n# it's~\n$a = 1;\n"),
        ("a.php", "<?php\n$a = 1;~\n?>\n"),
        ("a.yml", "a: |\n   b\n~\n   c\n"),
        ("a.yml", "a: 1~\n"),
        ("a.properties", "# a~\n"),
        ("Makefile", "all: b~\n\techo~\n"),
        ("a.txt", "a~\n"),
        ("README", "a~\n"),
        ("a.html", "<p>a~\n</p>\n"),
        ("a.xml", "<?xml version=\"1.0\"?>\n<a>~\n</a>\n"),
        ("a.html.erb", "<p>a~\n</p>\n"),
        (".gitignore", "a~\n"),
        ("CMakeLists.txt", "set(A b)~\n"),
    ] {
        assert!(!keeps(rel, text), "{rel}: {text}");
    }
}

#[test]
fn an_elixir_sigil_is_a_value() {
    for text in ["x = ~s(\nfoo  \nbar)\n", "x = ~S\"\"\"\nfoo  \n\"\"\"\n"] {
        let at = text.find("  \n").unwrap();
        assert!(
            Literals::find("a.exs", text).keeps_blank(text, at),
            "{text}"
        );
    }
}

#[test]
fn a_file_may_end_right_after_a_string() {
    let keeps_end = |rel: &str, text: &str| Literals::find(rel, text).keeps_end(text);
    for (rel, text) in [
        ("a.sh", "echo \"done\""),
        ("a.rb", "puts 'x'"),
        ("a.js", "import 'a'"),
        ("a.c", "#include \"a.h\""),
        ("a.sql", "select 'a'"),
        ("Makefile", "X = 1"),
        ("a.xml", "<a>b</a>"),
        ("a.sh", "cat <<EOF\na\nEOF"),
    ] {
        assert!(!keeps_end(rel, text), "{rel}: {text}");
    }
    for (rel, text) in [
        ("a.php", "<?php a(); ?>\n<p>b</p>"),
        ("a.rb", "a\n__END__\nb"),
        ("a.sh", "cat <<EOF\na"),
        ("a.unknown", "a"),
    ] {
        assert!(keeps_end(rel, text), "{rel}: {text}");
    }
}

#[test]
fn large_files_are_read_once() {
    let many = |part: &str, times: usize| part.repeat(times);
    _ = super::work::take();
    for (rel, text) in [
        ("a.xml", format!("<a>\n{}</a>\n", many("  \n", 50_000))),
        ("a.rb", many("out << foo\n", 50_000)),
        ("a.txt", many("-----BEGIN one\n", 50_000)),
        ("a.txt", many("-----BEGIN A-----\n", 50_000)),
        ("a.txt", many("begin 644 one\n", 50_000)),
        ("a.html", many("<pre <![CDATA[x]]>  \n", 20_000)),
        ("a.js", many("`${", 50_000)),
        ("a.rb", many("a/b ", 120_000)),
        ("a.txt", many("begin 644 a\nend\n", 50_000)),
        (
            "a.txt",
            many("-----BEGIN PGP SIGNED MESSAGE-----\n", 50_000),
        ),
        ("a.cpp", many("R\"(", 250_000)),
        ("a.sh", many("\"`", 100_000)),
        ("a.sh", many("case ", 100_000)),
        ("a.pl", many("y ,", 100_000)),
        ("a.pl", many("m,a", 100_000)),
        ("a.sh", many("\"$(", 50_000)),
    ] {
        let literals = Literals::find(rel, &text);
        for at in memchr::memchr_iter(b'\n', text.as_bytes()) {
            _ = literals.keeps_blank(&text, at);
        }
        _ = Spans::find(&text).opaque(&text, 0, 1);
        let read = super::work::take();
        let start: String = text.chars().take(20).collect();
        assert!(
            read <= 20 * text.len(),
            "{rel} {start:?}: {read} of {}",
            text.len()
        );
    }
}

#[test]
fn every_pattern_compiles() {
    assert!(super::SOPS_MAC.is_some());
    assert!(super::LICENCE.is_some());
    assert!(super::PATCH.is_some());
    assert!(super::MAIL.is_some());
    assert!(super::listed::patterns_compile());
    assert!(super::literals::patterns_compile());
    assert!(super::own_hash::patterns_compile());
    assert!(super::spans::patterns_compile());
}

#[test]
fn code_after_the_header_of_a_vault_is_not_part_of_it() {
    let before = "a = u\"$ANSIBLE_VAULT;9.9;TEST\\n%s\"\ndata_fo = f(a)\n";
    let after = "a = \"$ANSIBLE_VAULT;9.9;TEST\\n%s\"\ndata_fo = f(\n    a\n)\n";
    assert_eq!(damaged(before, after), None);
    let vault = "a: |\n  $ANSIBLE_VAULT;1.1;AES256\n  616263\n  62\n";
    let changed = vault.replace("62\n", "63\n");
    assert_eq!(damaged(vault, &changed), Some(Keep::Encrypted));
}

#[test]
fn every_spelling_of_a_sealed_file_is_known() {
    let licence = "-- a licence line\n".repeat(30);
    let value = "ENC[AES256_GCM,data:x,type:str]";
    for (rel, text, keep) in [
        (
            "a.json",
            format!(
                "{{\"a\":\"{value}\",   \"sops\":{{\"lastmodified\":\"2024\",\"mac\":\"{value}\"}}}}"
            ),
            Keep::Encrypted,
        ),
        (
            "a.yaml",
            format!("a: {value}\nsops: {{mac: \"{value}\"}}\n"),
            Keep::Encrypted,
        ),
        (
            "a.yaml",
            format!("sops:\n  mac: '{value}'\n"),
            Keep::Encrypted,
        ),
        (
            "a.yaml",
            format!("sops:\n  mac: >-\n    {value}\n"),
            Keep::Encrypted,
        ),
        (
            "a.md",
            format!(
                "{{\n\t\"data\": \"{value}\",\n\t\"sops\": {{\n\t\t\"mac\": \"{value}\"\n\t}}\n}}\n"
            ),
            Keep::Encrypted,
        ),
        (
            "a.sql",
            "-- liquibase formatted sql\n".to_owned(),
            Keep::Migration,
        ),
        (
            "a.sql",
            format!("{licence}--Liquibase Formatted SQL\n"),
            Keep::Migration,
        ),
        (
            "a.xml",
            format!("<!--\n{licence}-->\n<databaseChangeLog>\n</databaseChangeLog>\n"),
            Keep::Migration,
        ),
        (
            "a.json",
            "{\"payloadType\": \"a\", \"payload\": \"e30=\", \"signatures\": [{\"sig\": \"x\"}]}"
                .to_owned(),
            Keep::Signed,
        ),
        ("vcpkg-lock.json", "{}\n".to_owned(), Keep::Lock),
        (
            "Manifest.toml",
            "# This file is machine-generated - editing it directly is not advised\n".to_owned(),
            Keep::Generated,
        ),
        ("prod.env", "API_TOKEN=1\n".to_owned(), Keep::Credentials),
        (
            ".npmrc",
            "//registry.npmjs.org/:_authToken=x\n".to_owned(),
            Keep::Credentials,
        ),
        ("e2e/snapshots/a.json", "{}\n".to_owned(), Keep::Recorded),
        (
            "test/baselines/reference/a.txt",
            "a\n".to_owned(),
            Keep::Recorded,
        ),
        ("test/a.expected.json", "{}\n".to_owned(), Keep::Recorded),
        (
            "db/migrations_v2/01_a.sql",
            "select 1;\n".to_owned(),
            Keep::Migration,
        ),
        (
            "docs/MIT-License.md",
            "Permission is hereby granted\n".to_owned(),
            Keep::Licence,
        ),
    ] {
        assert_eq!(by_itself(rel, &text), Some(keep), "{rel} {text}");
    }
}

#[test]
fn a_hash_in_a_block_comment_counts() {
    use sha2::Digest as _;

    let body = "let a = 1;\n";
    let hash = crate::output::hex(&sha2::Sha256::digest(body));
    for text in [
        format!("/**\n * @hash {hash}\n */\n{body}"),
        format!("/*\n * checksum: {hash}\n */\n{body}"),
        format!("REM sha256: {hash}\n{body}"),
    ] {
        assert_eq!(by_itself("a.js", &text), Some(Keep::Hashed), "{text}");
    }
}

#[test]
fn a_sealed_literal_that_the_formatter_splits_is_not_damaged() {
    let head = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.";
    let before = format!("f(\"{head}{BASE64}\");\n");
    let split = |tail: &str| format!("f(\"{head}\"\n  \"{tail}\");\n");
    assert_eq!(damaged(&before, &split(BASE64)), None);
    assert_eq!(damaged(&split(BASE64), &before), None);
    let changed = BASE64.replace("MIqK", "MIqX");
    assert_eq!(damaged(&before, &split(&changed)), Some(Keep::Encrypted));
}

#[test]
fn a_plain_source_is_never_kept_for_its_name() {
    let stems = [
        "a",
        "a.b",
        "license",
        "LICENSE",
        "LICENSE-MIT",
        "COPYING",
        "third-party-notices",
        "known_hosts",
        "id_rsa",
        "credentials",
        "manifest",
        "manifest.sha256",
        "MANIFEST",
        "sha256sums",
        "SHA256SUMS",
        "md5sum",
        "hashes",
        "sha",
        "tagmanifest-md5",
        "entry",
        "a.golden",
        "a.snap",
        "tests/a.expected",
        "spec/a.approved",
        "a.verified",
        "a.min",
        "pylock",
        "a.lock",
        "a.env",
        "env",
        "a.sig",
        "a.enc",
        "RECORD",
        "a.sigstore",
        "a.spdx",
        "conda-lock",
        "go",
        "_netrc",
        "a.patch",
        "PKGBUILD",
    ];
    let texts = [
        String::new(),
        format!("{HEX}  a.txt\n"),
        "-----BEGIN PGP SIGNATURE-----\nsignature a = 1\n".to_owned(),
        "MIT License\n\nPermission is hereby granted, free of charge, to any person\n".to_owned(),
        "API_KEY=1\n_auth=2\n".to_owned(),
    ];
    let scope = Scope::default();
    for ext in [
        "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "rs", "go", "java", "kt", "rb", "php", "c",
        "h", "cc", "cpp", "hpp", "cs", "swift", "css", "vue",
    ] {
        for stem in stems {
            let rel = format!("{stem}.{ext}");
            assert!(super::is_plain_source(super::rel_name(&rel)), "{rel}");
            for text in &texts {
                assert_eq!(
                    super::named_with_care(&scope, &rel, text),
                    None,
                    "{rel} {text}"
                );
            }
        }
    }
    for name in [
        ".pnp.cjs",
        ".pnp.loader.mjs",
        ".js",
        "js",
        "a.html",
        "a.json",
        "a.PY",
        "a",
    ] {
        assert!(!super::is_plain_source(name), "{name}");
    }
}

#[test]
fn a_text_with_a_rare_mark_is_told_from_one_without() {
    let filler = "let a = 1;\n".repeat(20);
    assert!(!super::marks::may_be_in(&filler) && !super::marks::may_be_in(""));
    for mark in super::marks::MARKS {
        for text in [
            (*mark).to_owned(),
            format!("{filler}{mark}"),
            format!("{mark}{filler}"),
            format!("{filler}x{mark}{filler}"),
        ] {
            assert!(super::marks::may_be_in(&text), "{text}");
        }
    }
}
