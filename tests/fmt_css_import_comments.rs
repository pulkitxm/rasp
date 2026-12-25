#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const FUZZ_FIND: &str = include_str!("fixtures/fuzz/comment-before-import-url.scss");

const IMPORTS: &str = "@import /* a */ url() '';
@import /* a */ url(b) 'c' /* d */;
@import /* a */ 'x' foo(1);
@import /* a */ /* b */ url(b) c(d);
@import /* a */ url(b);
@import /* a */ url(b) 'c', 'd';
@import /* a */ 'a', 'b';
@import 'a' /* b */ 'c';
@import /* a */ url(one-long-path/another-long-path/a-third-long-path/style.css) 'media';
@import /* a */ url(one-long-path/another-long-path/a-third-long-path/style.css) 'c', 'd';
@import /* a */ url(one-long-path/another-long-path/style.css) 'c', 'another-long-name' e(f);
";

const SUPPORTS: &str = include_str!("fixtures/fuzz/comment-in-import-supports.scss");

const LINE_COMMENT_IN_SUPPORTS: &str =
    include_str!("fixtures/fuzz/line-comment-in-import-supports.scss");

const LINE_COMMENTS_IN_SUPPORTS: &str = "@import 'a' supports(not (a: b)
// one
); // two
@import 'a' supports(a: b // one
); // two
@import 'a' supports(// one
a: b);
@import 'a' supports((a: b) and (c: d) /* one */ // two
) print; // three
@import 'a' layer(x) supports((a: b) // one
) print;
@import 'a' supports(selector(a > b) // one
); // two
@import url(a) supports((a: b) // one
) print;
@import 'a' supports(not (a: b)) // one
;
@import 'a' supports(background: url('//a.b/c')
) print;
";

const TAILS: &str = "@import 'x' foo(1), /* b */ bar(2);
@import /* a */ 'x' foo(1), /* b */ bar(2) /* c */;
@import /* a
 * b */ 'a', 'c';
@import url() /* b */ supports(display: grid);
@import 'x' foo(1),,bar(2);
@import 'x' foo(1), /* b */, bar(2);
";

const SCSS_TAILS: &str = "@import 'x' foo(1), // b
 bar(2);
@import /* a */ 'x' foo(1), // b
 bar(2);
@import // a
 'long path' foo(1) bar /* t */;
@import /* a */ \"a#{$x}b\", 'c';
";

const LESS_TAILS: &str = "@import (reference) 'x' foo(1), /* b */ bar(2);
@import (reference) url() /* b */ supports(display: grid);
@import (reference) \"a@{x}\" /* b */ c(d);
";

const LESS_PARENTHESES: &str = "a {
  a: (/* b */ c);
  b: (/* b */ var(--x));
  c: src/* a */(/* b */ var(--x));
  d: (/* a */ (/* b */ c /* d */) /* e */);
  e: (/* a */ (/* b */ @c /* d */) + 1 /* e */);
  f: (// b
    c);
}
";

const SCSS: &str = "@import // a
  url() '';
@import url(/* a */) '';
@use /* a */ 'x' /* b */;
@use 'x' /* a */ as /* b */ y;
@use /* a */ 'x' with (/* b */ $a: 1);
@use/**/'x';
@forward /* a */ 'x';
@forward 'x' /* a */ show /* b */ y;
@forward/**/'x';
@namespace /* a */ url();
@namespace a /* b */ url(x);
@layer /* a */ b;
a {
  @include /* a */ foo;
  @include foo(/* a */ 1, 2 /* b */);
  @include/**/foo('');
  @include foo /* a */ { b: c }
}
";

const VALUES: &str = "a {
  a: /* a */ url();
  b: url(/* a */);
  c: url() /* a */ url();
  d: url()/**/url()'';
  e: src(/* a */ 'x');
  f: /* a */ src('x' /* b */);
  g: src(/* a */ 'x' /* b */);
  h: url('x' /* a */);
  i: image-set(/* a */ url(x) 1x, /* b */ 'y' 2x /* c */);
  j: image-set(url() /* a */ 1x);
  k: /**/image-set(/**/url()''/**/);
}
";

#[test]
fn a_comment_glued_between_import_and_its_url_is_printed_once() {
    assert_matches_prettier("found.scss", FUZZ_FIND);
    assert_matches_prettier("found.css", FUZZ_FIND);
    assert_matches_prettier("found.less", FUZZ_FIND);
}

#[test]
fn a_comment_before_an_import_path_is_a_word_of_the_import() {
    for name in ["imports.css", "imports.scss", "imports.less"] {
        assert_matches_prettier(name, IMPORTS);
    }
}

#[test]
fn a_comment_in_the_tail_of_an_import_is_printed_once() {
    for name in ["tails.css", "tails.scss", "tails.less"] {
        assert_matches_prettier(name, TAILS);
    }
    assert_matches_prettier("tails.scss", SCSS_TAILS);
    assert_matches_prettier("tails.less", LESS_TAILS);
}

#[test]
fn a_comment_that_starts_a_less_parenthesis_stays_first() {
    assert_matches_prettier("parentheses.less", LESS_PARENTHESES);
}

#[test]
fn comments_in_the_other_scss_at_rules_stay_in_place() {
    assert_matches_prettier("rules.scss", SCSS);
}

#[test]
fn comments_around_urls_in_values_stay_in_place() {
    assert_matches_prettier("values.scss", VALUES);
}

#[test]
fn windows_line_endings_and_a_byte_order_mark_change_nothing() {
    assert_matches_prettier("crlf.scss", &IMPORTS.replace('\n', "\r\n"));
    assert_matches_prettier("bom.scss", &format!("\u{feff}{IMPORTS}"));
}

#[test]
fn a_comment_at_the_end_of_an_import_condition_stays_in_its_parentheses() {
    for extension in ["css", "scss", "less"] {
        assert_matches_prettier(&format!("supports.{extension}"), SUPPORTS);
    }
}

#[test]
fn a_line_comment_in_an_import_condition_does_not_join_the_next_one() {
    for extension in ["scss", "less"] {
        let name = format!("line.{extension}");
        assert_matches_prettier(&name, LINE_COMMENT_IN_SUPPORTS);
        assert_matches_prettier(&name, LINE_COMMENTS_IN_SUPPORTS);
        assert_matches_prettier(&name, &LINE_COMMENTS_IN_SUPPORTS.replace('\n', "\r\n"));
    }
}

#[test]
fn a_line_comment_behind_a_custom_property_does_not_hide_the_parenthesis() {
    assert_matches_prettier(
        "property.scss",
        include_str!("fixtures/fuzz/line-comment-behind-custom-property-in-import-supports.scss"),
    );
}

#[test]
fn no_space_goes_before_the_parenthesis_behind_a_negated_import_condition() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = "@import 'a' supports(not // c
 (display: grid));
@import 'a' supports(// c
not (a: b));
@import 'a' supports(// c
selector(a > b));
";
    let formatted = "@import \"a\" supports(not // c
  (display: grid));
@import \"a\" supports(// c
  not (a: b));
@import \"a\" supports(// c
  selector(a > b));
";
    for text in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "negated.scss", text);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}
