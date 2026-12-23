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
