#![cfg(feature = "js")]
#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "a rule of a style sheet looks like an argument"
)]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::{assert_matches_prettier, format_stdin};

fn formatted(name: &str, text: &str) -> String {
    let rasp = std::path::PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(&rasp, &["fmt"], name, text);
    assert!(
        output.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn assert_formats(name: &str, text: &str, expected: &str) {
    assert_eq!(formatted(name, text), expected);
    assert_eq!(formatted(name, expected), expected);
}

fn assert_refused(name: &str, text: &str, reason: &str) {
    let rasp = std::path::PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(&rasp, &["fmt"], name, text);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{text}");
    assert!(stderr.contains(reason), "{stderr}");
}

#[test]
fn a_slash_never_opens_a_comment_with_what_follows_it() {
    let expected = "a {\n  d: / /;\n  e: t(/ *);\n}\n";
    assert_formats("a.less", "a{d:/\n/;e:t(/\n*)}", expected);
    let expected = "a {\n  h: (((2, / /(((()))))));\n}\n";
    assert_formats("a.scss", "a{h:(((2,/\t/(((()))))))}", expected);
    let expected = "a {\n  b:/**/ / /;\n}\n";
    assert_formats("a.css", "a{b:/**//\t/}", expected);
}

#[test]
fn a_comment_inside_a_selector_of_an_at_rule_stays_there() {
    assert_matches_prettier("nest.css", "@nest &/**/.b{r:s}\n");
    assert_matches_prettier(
        "root.scss",
        "@at-root .f/*a*/.r{a:b}\n@at-root f//\nr{a:b}\n",
    );
    assert_matches_prettier("not.scss", "@at-root .a:not(/*q*/.b){r:s}\n");
}

#[test]
fn a_comment_after_content_stays_inside_its_block() {
    let expected = "@mixin a {
  b {
    @content; /* c */
  }
  @content /* d */;
}
";
    assert_formats(
        "a.scss",
        "@mixin a{b{@content/* c */}@content /* d */;}",
        expected,
    );
}

#[test]
fn a_bracket_apart_from_a_variable_is_no_lookup() {
    assert_matches_prettier(
        "a.less",
        "a{r:@o [E y];r:@g [/];r:@c [][0];r:@o [@y];r:@o [@y] [@z];r:@o [ @@y ][ p ];r:@o [p][@y]}
b{grid-template-columns:@gutter [content] 1fr [end]}
",
    );
}

#[test]
fn a_mixin_named_like_a_number_keeps_its_name() {
    let expected = ".a {\n  .1x;\n  .0-m;\n  .0b(1,0.5);\n  .5b .c(1) !important;\n}\n";
    let source = ".a{.1x;.0-m;.0b(1.0,.5);.5b .c(1.0) !important}";
    assert_formats("a.less", source, expected);
}

#[test]
fn a_semicolon_in_a_string_or_a_comment_ends_no_nested_declaration() {
    let source = "a{--b:{ /* d;e */ b:\"c;d\";g:url(data:a;b);/* 1 */;/* 2 */}}";
    let expected = "a {
  --b: {
    /* d;e */
    b: \"c;d\";
    g: url(data:a;b); /* 1 */
    /* 2 */
  };
}
";
    assert_formats("a.css", source, expected);
}

#[test]
fn tokens_of_a_prelude_keep_their_borders() {
    assert_matches_prettier("media.scss", "@media(#{})#{}{}\n");
    assert_matches_prettier("groups.scss", "a{@media({})(#{}){a{}}}\n");
    assert_matches_prettier("import.scss", "@import url()c\nurl(h://);\n");
    assert_matches_prettier("nested.scss", "a{d:.g{b:c}}\n");
    assert_formats("mixin.css", "@mixin(];", "@mixin (];\n");
}

#[test]
fn a_number_without_its_exponent_keeps_the_letter() {
    let expected = "a {\n  b: 5e- 5e+ 1e3;\n  b: h(..9) 1..5;\n}\n";
    assert_formats("a.css", "a{b:5e- 5e+ 1E+3;b:h(..9) 1..5}", expected);
}

#[test]
fn an_address_without_quotes_holds_no_comment() {
    let source = "a {
  b: url(/a/*.png);
  c: url(data:*/*;base64,AAAA);
  d: url(/*x);
  e: url(/*.png) url(//f/*);
}
";
    for name in ["a.css", "a.scss", "a.less"] {
        assert_formats(name, source, source);
    }
    let last = "@import url(/a/*.css);\n";
    let block = "@-moz-document url-prefix(http://x.com/) {\n  a {\n    b: c;\n  }\n}\n";
    let domain = "@document domain(//x.com) {\n  a {\n    b: c;\n  }\n}\n";
    for name in ["a.css", "a.scss", "a.less"] {
        for source in [last, block, domain] {
            assert_formats(name, source, source);
        }
    }
}

#[test]
fn an_address_may_hold_a_call_in_its_interpolation() {
    let import = "@import url(//a.b/c?d=#{ get-font('E') }:100,300&display=swap);\n";
    assert_formats("a.scss", import, import);
    for address in [
        "//x/#{f($n)}.png",
        "//x/#{f(\"n\")}/y.png",
        "https://x/#{$a + 'n'}.png",
        "//x/#{map.get($n,'a')}.png",
        "/a/*#{f(1)}//b.png",
    ] {
        let source = format!("a {{\n  b: url({address});\n  c: d;\n}}\n");
        assert_formats("a.scss", &source, &source);
        let last = format!("$b: url({address});\n");
        assert_formats("a.scss", &last, &last);
    }
}

#[test]
fn an_address_with_an_interpolation_holds_no_comment() {
    let source =
        "@import url(//a.b/c?d=#{ e('F g') }:100,300&h=i);\na {\n  b: url(//c/#{$d}/*.png);\n}\n";
    assert_formats("a.scss", source, source);
}

#[test]
fn slashes_in_a_custom_property_of_scss_are_text() {
    let expected = "a {\n  --b: //cdn.x/y;\n  --c: (//x.y);\n  d: e; // don't\n}\n";
    let source = "a{--b: //cdn.x/y;--c: (//x.y);d:e; // don't\n}";
    assert_formats("a.scss", source, expected);
}

#[test]
fn a_dot_before_a_hyphen_is_refused_where_it_would_name_a_class() {
    let reason = "a class name cannot start this way";
    assert_refused("a.css", "a:x.-{}", reason);
    assert_refused("a.less", "a{b:x.-;c:d}", reason);
    let expected = "a {\n  b: move(0, .-5px);\n}\n";
    assert_formats("a.css", "a{ b:move(0,.-5px)}", expected);
}

#[test]
fn what_stops_the_parser_is_refused_before_it() {
    assert_refused("a.scss", "a{@extend b !-;}", "`!-` starts no name");
    assert_refused("a.less", "a{url(.-}", "expect token `(`, but found `{`");
    let reason = "a call of `@a` is no media query";
    assert_refused("a.less", "@media screen and @a(){}", reason);
    let kept = "/* @media @a() :nth-child(+-) */\n@media @b and (c) {\n  @a();\n}\n";
    assert_formats("a.less", kept, kept);
    let kept = "a {\n  b: \"!-\";\n  c: 1+-2;\n}\n";
    assert_formats("a.scss", kept, kept);
}

#[test]
fn a_comment_before_a_comma_that_goes_stays() {
    assert_formats("a.css", "@if a/*b*/,{}", "@if a /*b*/ {\n}\n");
    assert_formats("a.less", "@media @a /*b*/,{}", "@media @a /*b*/ {\n}\n");
}

#[test]
fn an_address_with_blanks_keeps_its_dots() {
    let kept = "a {\n  b: url(img 3.png);\n  c: url(my img 3.50.png) d;\n}\n";
    for name in ["a.css", "a.scss", "a.less"] {
        assert_formats(name, kept, kept);
    }
}

#[test]
fn a_percentage_after_a_comment_is_still_taken_away() {
    assert_formats("a.scss", "a{b:1/**/-5%}", "a {\n  b: 1 /**/ - 5%;\n}\n");
    assert_formats("a.less", "a{b:1/**/-5%}", "a {\n  b: 1 /**/-5%;\n}\n");
    assert_formats("a.scss", "a{b:1 -5%}", "a {\n  b: 1 -5%;\n}\n");
}

#[test]
fn a_string_in_a_custom_property_block_stays() {
    let expected = "a {\n  --b: {\n    c: \"/* d */  e\";\n    f: g;\n  };\n}\n";
    assert_formats("a.css", "a{--b:{c:\"/* d */  e\";f:g}}", expected);
}

#[test]
fn a_line_comment_never_takes_the_end_of_a_declaration() {
    let expected = "a {\n  --b: {c//\n;d};\n}\n";
    assert_formats("a.less", "a{--b:{c//\n;d}}", expected);
    let expected = "a {\n  /* prettier-ignore */\n  b:1 //c\n;\n  d: e;\n}\n";
    assert_formats("a.scss", "a{/* prettier-ignore */b:1 //c\n;d:e}", expected);
}

#[test]
fn a_gap_before_a_class_in_a_prelude_stays() {
    assert_formats("a.css", "@if a\n.b{}", "@if a .b {\n}\n");
    assert_formats("a.css", "@include(c.0);", "@include (c.0);\n");
    assert_formats("a.css", "@mixin a($b ...);", "@mixin a($b...);\n");
}

#[test]
fn an_escape_before_a_line_break_keeps_the_line_break() {
    let expected = "{\n  &:0\\\n  {\n    c:;\n  }\n}\n";
    assert_formats("a.css", "{&:0\\\n{c:}}", expected);
    for name in ["a.css", "a.scss", "a.less"] {
        assert_formats(name, "a/**/\\\n{b:c}", "a/**/\\\n{\n  b: c;\n}\n");
    }
}

#[test]
fn what_never_closes_is_refused() {
    assert_refused("a.css", "a{r:a(\"\n)}", "unterminated string");
    assert_refused("a.css", "{@r\"\n}", "unterminated string");
    assert_refused("a.css", "a{b:c}/*", "unterminated comment");
    assert_refused("a.scss", "@a#{", "unterminated interpolation");
    assert_refused("a.scss", "a{b:c(\"#{)}//\"", "unterminated interpolation");
    assert_refused("a.scss", "@l(#{})url(", "unterminated parenthesis");
}

#[test]
fn a_broken_interpolation_in_a_comment_is_no_error() {
    assert_formats("a.scss", "// #{)\na{b:c}", "// #{)\na {\n  b: c;\n}\n");
}

#[test]
fn no_gap_appears_in_a_call_or_a_word() {
    let source = "a{p:(&c());r:(s.$o());t:+.y}\n@while(v>y#r){a{b:c}}";
    let expected = "a {\n  p: (&c());\n  r: (s.$o());\n  t: +.y;\n}\n@while (v>y#r) {\n  a {\n    b: c;\n  }\n}\n";
    assert_formats("a.scss", source, expected);
}

#[test]
fn numbers_with_two_dots_and_escaped_dots_stay() {
    assert_formats("a.less", "a{s:1.0.0*2}", "a {\n  s: 1.0.0*2;\n}\n");
    assert_formats("a.less", ".b(\\.0){c:d}", ".b(\\.0) {\n  c: d;\n}\n");
}

#[test]
fn a_percentage_with_more_behind_it_is_still_taken_away() {
    let expected = "t: a /**/ - 5% {\n  b: c;\n}\n";
    assert_formats("a.scss", "t:a/**/-5%{b:c}", expected);
    assert_formats("a.scss", "a{h:x/**/-0%2}", "a {\n  h: x /**/ - 0%2;\n}\n");
}

#[test]
fn a_number_glued_to_a_sign_or_a_name_stays() {
    let source = "a{b:a(@m.5);c:(@.9);d:(#.4);e:h(..9)}";
    let expected = "a {\n  b: a(@m.5);\n  c: (@.9);\n  d: (#.4);\n  e: h(..9);\n}\n";
    assert_formats("a.css", source, expected);
}

#[test]
fn an_interpolated_address_keeps_its_blanks() {
    let expected = "a {\n  b: url(#{$p}/a 1.50.png);\n}\n";
    assert_formats("a.scss", "a{b:url(#{$p}/a 1.50.png)}", expected);
}

#[test]
fn a_less_sign_after_a_comment_keeps_its_meaning() {
    let source = "a{b:auto/* x */-5%;c:auto/* x */-5px;d:auto/* x */-@e;f:1px/* x */-5px}";
    let expected = "a {\n  b: auto /* x */-5%;\n  c: auto /* x */-5px;\n  d: auto /* x */-@e;\n  f: 1px /* x */ - 5px;\n}\n";
    assert_formats("a.less", source, expected);
}

#[test]
fn a_division_before_a_comment_stays() {
    let source = "a{font:$i+5px/ // c\n$h{x:y}}";
    let expected = "a {\n  font: $i + 5px/ // c\n    $h {\n    x: y;\n  }\n}\n";
    assert_formats("a.scss", source, expected);
}

#[test]
fn a_plus_after_a_line_comment_is_no_sign() {
    assert_formats("a.scss", "$a:1px// c\n+2px;", "$a: 1px // c\n  + 2px;\n");
}

#[test]
fn an_address_with_an_interpolated_string_keeps_what_follows() {
    let expected = "a {\n  b: url(\"@{c}.svg\" d e);\n}\n";
    assert_formats("a.less", "a{b:url(\"@{c}.svg\" d e)}", expected);
}

#[test]
fn an_interpolation_glued_to_a_color_stays_glued() {
    let expected = "a {\n  b: #ff#{$c} + $d;\n}\n";
    assert_formats("a.scss", "a{b:#ff#{$c} + $d}", expected);
}

#[test]
fn an_open_combinator_after_an_at_rule_name_stays() {
    let expected = "@at-root:t> {\n}\n";
    assert_formats("a.scss", "@at-root:t>{}", expected);
}

#[test]
fn a_custom_property_block_keeps_colons_in_strings_and_addresses() {
    let expected = "a {\n  --b: {\n    url(:c);\n    \"x:y\": z;\n  };\n}\n";
    assert_formats("a.css", "a{--b:{url(:c);\"x:y\" :z}}", expected);
}

#[test]
fn numbers_joined_by_dots_stay() {
    assert_formats("a.less", "@t:g/.0.0;", "@t: g/.0.0;\n");
}

#[test]
fn a_style_sheet_that_would_lose_a_sign_is_refused() {
    assert_refused(
        "a.css",
        "{b:(;>>>{})}",
        "formatting would change how often `>` stands here",
    );
}

#[test]
fn an_address_keeps_every_blank_and_comment_sign() {
    let expected = "a {\n  b: url(g/* */);\n  c: url(a  b);\n  d: url(e,f);\n}\n";
    assert_formats("a.css", "a{b:url(g/* */);c:url(a  b);d:url(e,f)}", expected);
}

#[test]
fn a_page_whose_styles_would_lose_a_sign_is_refused_by_line() {
    let lost = "formatting would change how often `>` stands here";
    let page = "<style>\na{b:(;>>>{});c:\"x\\\n    y\"}\n</style>\n";
    for name in ["a.vue", "a.html", "a.svelte", "a.astro"] {
        assert_refused(name, page, &format!("in the styles on line 2: {lost}"));
        let later = format!("<style>\na{{b:c}}\n</style>\n\n{page}");
        if name != "a.svelte" {
            assert_refused(name, &later, &format!("in the styles on line 6: {lost}"));
        }
    }
    let attribute = "<p>a</p>\n<p style=\"b: (;>>>{})\">x</p>\n";
    assert_refused(
        "a.html",
        attribute,
        &format!("in the styles on line 2: {lost}"),
    );
    let code = "# a\n\n```css\na{b:c}\n```\n\n```css\na{b:(;>>>{})}\n```\n";
    assert_refused("a.md", code, &format!("in the styles on line 8: {lost}"));
    let quoted = "- a\n\n  ```css\n  a{\n  b:(;>>>{})}\n  ```\n";
    assert_refused("a.md", quoted, &format!("in the styles: {lost}"));
    let twice = "<!-- a{b:(;>>>{})} -->\n<style>a{b:(;>>>{})}</style>\n";
    assert_refused("a.html", twice, &format!("in the styles on line 2: {lost}"));
    let code = "# a\n\n```html\n<style>a{b: (;>>>{})}</style>\n```\n";
    assert_refused("a.md", code, &format!("in the styles on line 4: {lost}"));
}

#[test]
fn a_template_whose_styles_would_lose_a_sign_stays_in_its_script() {
    let html = "html`<style>a{b: (;>>>{})}</style><p>x</p>`";
    let source = format!("const   a = {html}\nconst b = html`<p >c</p>`\n");
    let expected = format!("const a = {html};\nconst b = html`<p>c</p>`;\n");
    assert_formats("a.js", &source, &expected);
    let source = format!("<script>\nconst   a = {html}\n</script>\n");
    let expected = format!("<script>\nconst a = {html};\n</script>\n");
    assert_formats("a.vue", &source, &expected);
    let markdown = "markdown`\n  ~~~css\n  a{b: (;>>>{})}\n  ~~~\n`";
    let source = format!("const   a = {markdown}\n");
    assert_formats("a.js", &source, &format!("const a = {markdown};\n"));
}

#[test]
fn a_refused_page_is_named_and_fails_the_run() {
    let project = tempfile::tempdir().unwrap();
    let page = "<style>\na{b:(;>>>{})}\n</style>\n";
    std::fs::write(project.path().join("page.vue"), page).unwrap();
    for arguments in [&["fmt"][..], &["fmt", "--check"]] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(arguments)
            .current_dir(project.path())
            .output()
            .unwrap();
        let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(!output.status.success(), "{arguments:?} {said}");
        assert!(
            said.contains("page.vue") && said.contains("how often `>` stands here"),
            "{arguments:?} {said}"
        );
    }
    let kept = std::fs::read_to_string(project.path().join("page.vue")).unwrap();
    assert_eq!(kept, page);
}

#[test]
fn an_unknown_rule_that_ends_after_a_comment_gets_one_semicolon() {
    let once = "@a url(#{}// k)\n*;\n";
    assert_formats("a.scss", "@a url(#{}// k)\n*", once);
}

#[test]
fn a_number_never_takes_part_of_the_name_beside_it() {
    let expected = "a {\n  b: 5e0e6;\n  c: : s-.1;\n  d: 5em;\n  e: 1 -0.5;\n}\n";
    assert_formats("a.css", "a{b:5e0e6;c: :s-.1;d:5e0em;e:1 -.5}", expected);
}

#[test]
fn an_address_in_an_unknown_rule_or_block_keeps_its_comment_signs() {
    let rule = "@b \"\"url(x/**/);\n";
    assert_formats("a.scss", "@b\"\"url(x/**/);", rule);
    let block = "{\n  --: {\n    : url(/**/b);\n  };\n}\n";
    assert_formats("a.css", "{--:{:url(/**/b)}}", block);
}

#[test]
fn a_placeholder_after_nested_properties_is_a_rule() {
    assert_matches_prettier(
        "a.scss",
        "a{font:{family:x}\n%b {c:d}\nfont:{size:1px}\n\n// c\n%e:hover {f:g}\nh:#{$i} %j}\n",
    );
}

#[test]
fn a_remainder_in_a_math_function_is_read() {
    assert_matches_prettier(
        "a.scss",
        "a{b:round($c % 10);d:max($e % 2,3px);f:calc(5 % $g)}\n",
    );
}

#[test]
fn a_property_that_starts_with_a_digit_is_read() {
    assert_matches_prettier("a.less", ".a(){\n  2xs   : @b;xs:c;3x:1.50px}\n");
}

#[test]
fn a_mixin_call_in_a_value_keeps_the_semicolon_that_makes_one_list() {
    let expected = "a {\n  b: .c(1, 2;)[d];\n  e: .c(1, 2);\n  f: .c(1; 2;)[];\n}\n";
    assert_formats(
        "a.less",
        "a{b:.c(1, 2;)[d];e:.c(1,2);f:.c(1;2;)[]}",
        expected,
    );
}

#[test]
fn a_percent_sign_in_a_comment_or_string_ends_no_properties() {
    let source = "a{b:{c:d} /* } %e */ // } %f\n g:\" } %h\"}\ni{j:{k:l}\n// it's\n%m {n:o}}\n";
    assert_matches_prettier("a.scss", source);
}

#[test]
fn an_address_with_a_dot_before_a_hyphen_is_read_as_an_address() {
    for source in [
        "a{b:url(a.-1) ~\".x\"}",
        ".a{.m(url(img/v1.-/b.png) \"a.b\" 1);}",
        "a{.m(// c\nurl(a.-1));}",
        ".a{.m(url(a.-1); url(b.-1));}",
        ".a{.m(1; url(http://x.y/a.-1));}",
        ".a{b:url(a.-1) /* x.y */ no-repeat}",
        ".a{b:f(url(a.-1) ~\"1.5\")}",
        ".a{b:f(url(a.-1)/2)}",
        "a{b:url(a\\).-1) c}",
        "a{b:url( a\\ b.-1 )}",
        "@media (a:url(.-)){a{b:c}}",
        "@import (css) url(http://x.y/a.-1) screen;",
    ] {
        assert_matches_prettier("a.less", &format!("{source}\n"));
    }
    assert_formats(
        "a.less",
        "a{b:if((url(data:image/png;base64,a.-1) 1),1,2)}\n",
        "a {\n  b: if((url(data:image/png;base64,a.-1) 1),1,2);\n}\n",
    );
    assert_refused("a.less", ".-1{b:c}\n", "a class name cannot start this way");
}

#[test]
fn a_comma_after_a_percent_sign_is_not_doubled() {
    let sheet = "$m: (\n  k: #{$x}-5%,\n);\n";
    assert_formats("a.scss", "$m: (k: #{$x}-5%);\n", sheet);
    assert_formats("a.scss", sheet, sheet);
    assert_formats(
        "a.scss",
        "$m: (\n  a: b // one, two,\n);\n",
        "$m: (\n  a: b, // one, two,\n);\n",
    );
}

#[test]
fn a_minus_before_the_name_of_a_module_keeps_its_space() {
    for (value, printed) in [
        ("1px + - m.$a", "1px + - m.$a"),
        ("- m.$a", "- m.$a"),
        ("- m.f(1)", "- m.f(1)"),
        ("-m.f(1)", "-m.f(1)"),
        ("- null", "- null"),
        ("- a", "-a"),
    ] {
        assert_formats(
            "a.scss",
            &format!("a{{b:{value}}}\n"),
            &format!("a {{\n  b: {printed};\n}}\n"),
        );
    }
}

#[test]
fn a_color_beside_parentheses_in_less_is_no_call() {
    for value in ["#fff (2)", "0 0 1px #ccc (1px + 2px)", "#ns(2)"] {
        let sheet = format!("a {{\n  b: {value};\n}}\n");
        assert_formats("a.less", &sheet, &sheet);
    }
}
