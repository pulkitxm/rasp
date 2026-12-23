#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier as check, format_stdin};

#[test]
fn a_call_after_a_key_starts_on_the_line_of_the_key() {
    check(
        "a.scss",
        "@function tokens($system) {
  @return (base: (line-height: map.get($system, body-medium-line-height-of-the-theme), size: map.get($system, body-medium-size)), color: palette($system, primary));
}
$map: (expansion-header-collapsed-state-height: map.get((0: 48px, -1: 44px), $density-scale), other: 1px);
@include theme.set-tokens($header-text-line-height: map.get($system, body-medium-line-height), $size: 1px);
",
    );
}

#[test]
fn a_not_before_a_parenthesis_is_a_call_in_scss() {
    check(
        "a.scss",
        "@function f($a, $b) {
  @if not ($a and $b) { @return not ($a); }
  @return $a, not( $b ), (not ($a) or $b);
}
@include foo($a, not ($b));
",
    );
}

#[test]
fn a_division_after_a_call_keeps_its_spaces() {
    check(
        "a.css",
        "a { content: var(--a)/\"\"; content: var(--b) / \"b\"; font: 12px/var(--line) serif; grid-area: 1/2/3/4; }
",
    );
}

#[test]
fn a_long_condition_breaks_like_one_list() {
    check(
        "a.scss",
        "a {
  @if $first-long-variable-name == $second-long-variable-name and $third-long-variable-name != null { b: c; }
  @else if (map.has-key($first-long-variable-name, $key) and map.has-key($second-long-variable-name, $key)) { b: d; }
  @each $name, $value in (first-long-name: 10px, second-long-name: 20px, third-long-name: 30px, fourth: 1px) { b: $value; }
}
",
    );
}

#[test]
fn a_declaration_in_a_loop_breaks_at_every_space() {
    check(
        "a.scss",
        "a {
  @each $name in $names {
    padding: 0 map.get($configuration-of-the-component, padding-horizontal) 0 map.get($configuration, left);
  }
  padding: 0 map.get($configuration-of-the-component, padding-horizontal) 0 map.get($configuration, left);
}
",
    );
}

#[test]
fn an_interpolation_in_a_value_is_filled_like_the_list_around_it() {
    check(
        "a.scss",
        "$value: #{max($first-long-variable-name, $second-long-variable-name, $third-long-variable-name)} !default;
a { --shadow: #{shadow($first-long-variable-name, $second-long-variable-name, $third-variable)}; b: #{$a, $b $c}; }
",
    );
}

#[test]
fn arithmetic_in_less_is_filled_like_a_list() {
    check(
        "a.less",
        "@a: -((@first-long-variable-name * 2) + @second-long-variable-name + @third-long-variable-name + @b);
a { margin: -@a -@b; border: 1px solid @x -
 #555; width: @op/100; font: normal normal normal @size/@line-height FontAwesome; }
",
    );
}

#[test]
fn a_comment_before_an_entry_of_a_map_is_kept() {
    check(
        "a.scss",
        "@function tokens($system) {
  @return (base: (
    // The size of the target.
    size: map.get($system, body-medium-line-height-of-the-theme-of-the-page),
    color: red), other: palette($system, primary));
}
",
    );
}

#[test]
fn a_guard_in_less_breaks_with_its_selector() {
    check(
        "a.less",
        ".tile-default:not(.preserve-color):extend(.light all) when (@tile-default-color-mode = light) { a: b; }
.dropdown :focus-visible when not (@dropdown-color-mode = @inverse-global-color-mode-of-all) { a: b; }
.generator-popover-preset-color(@index: length(@preset-colors)) when (@index   >   0) and (@b = 1.0) { a: b; }
.m(@a)when(@a) { a: b; }
.m(@a) when (@a), (@b   >   1.0) { a: b; }
",
    );
}

#[test]
fn a_space_before_the_arguments_of_a_mixin_is_a_place_to_break() {
    check(
        "a.less",
        ".gradient-from-top-to-bottom-with-three-stops (@from, @to, @first-position, @first-color, @last) { a: b; }
a {
  .gradient-from-top-to-bottom   (@from, @to, @first-position, @first-color, @last-position, @last);
  #namespace  >  .gradient-from-top-to-bottom(@from, @to, @first-position, @first-color, @last-position);
  .b   (1.0);
}
",
    );
}

#[test]
fn an_empty_line_between_the_entries_of_a_map_is_kept() {
    check(
        "a.scss",
        "$a: (
  b: 1,

  // c
  d: 2,


  e: 3
);
$f: () !default;
$g: map.merge((), $h);
a { @include a-mixin-with-a-name-that-is-longer-than-the-width-of-a-line-in-this-file-here(); }
",
    );
}

#[test]
fn the_argument_of_a_pseudo_element_breaks_like_the_one_of_a_pseudo_class() {
    check(
        "a.css",
        ":host(.fab-vertical-top.fab-edge) ::slotted(ion-fab-button.fab-button-small.fab-button-large) { a: b; }
a::part(the-name-of-the-first-part the-name-of-the-second-part the-name-of-the-third-part) { a: b; }
a::part(b   c)::slotted( d ) { a: b; }
",
    );
}

#[test]
fn the_parameters_of_a_module_rule_are_printed_like_a_value() {
    check(
        "a.scss",
        "@use \"theme\" with ($background: #f0f1eb,
  $main: \"'Palatino Linotype', 'Book Antiqua', Palatino, FreeSerif, serif, sans-serif\",
  $hover: color.scale($the-active-color-of-the-page, $lightness: 25.0%, $saturation: 10%),
  $shadow: #{0 1px 0 #ccc,
  0 2px 0 #c9c9c9},
  $shadows: (0 1px 0 #ccc, 0 2px 0 #c9c9c9));
@use   'a'   as   b;
@forward   \"library\"   show   border, $border-color,$border-width, $border-style, $border-radius-of-the-page;
@forward 'a' as b-*;
",
    );
}

#[test]
fn an_empty_line_is_read_from_the_end_of_the_comment_before_it() {
    check(
        "a.css",
        "a { b: c }/*
 d

 e
*/
f { g: h } /* i */

j { k: l } /* m

*/ n { o: p }
",
    );
    check(
        "a.scss",
        "@if a { b: c }

// d
@else if e { f: g }
// h


// i

@else if j { k: l } // m

@else { n: o }
",
    );
}

#[test]
fn an_interpolation_in_a_selector_is_kept_as_written() {
    check(
        "a.scss",
        ".#{bem(\"icon\", \"\" ,\"check\")}, .a.#{bem('icon'  ,1.0)} { a: b; }
.#{$property-class + $infix + $property-class-modifier}-#{$pseudo}:#{$pseudo} { a: b; }
.#{$prefix}size-#{$i}#{if($target == \"\", \"\", \"-\"   +  $target)} { a: b; }
#{selector('a',$b)} { a: b; }
a { &:nth-child(#{$n}n+1):last-child, &-#{$n}>b[c=#{$d}] { a: b; } }
a { &-#{$b}>{ c { d: e; } } > #{$a} { b: c; } }
.#{lib.$class-prefix}content:not(.#{lib.$class-prefix}content-that-is-long):hover>a.b { a: b; }
",
    );
    check(
        "a.less",
        "a {
  .@{prefix}-item:not(.@{prefix}-item-with-a-name-that-is-long-enough-to-need-another-line-here) { b: c; }
  &:not(.@{prefix}-item):not(.b)>.@{prefix}-c, #@{d}+[e=@{f}] { b: c; }
}
",
    );
}

#[test]
fn a_selector_after_at_root_is_one_level_in() {
    check(
        "a.scss",
        "a {
  @at-root .#{$main-content-class-name}.main-content-class-name .off-canvas.position-#{$position} { a: b; }
  @at-root .main-content-class-name-of-the-page.main-content-class-name .off-canvas.position { a: b; }
  @at-root .b,.c { a: b; }
}
",
    );
}

#[test]
fn the_selector_in_a_supports_rule_breaks_only_when_it_does_not_fit() {
    check(
        "a.css",
        "@supports not selector(:focus-visible-with-a-name-of-the-class-that-is-long-one) { a { b: c } }
@supports (display:grid) and (not (display:inline-grid)) and selector(:focus-visible   >   a) { a { b: c } }
@supports selector( :focus-visible,a[b=c] ) and (color:red) { a { b: c } }
@supports selector(.a-class-with-a-name-that-is-long:not(.another-class-with-a-long-name)>.b) { a { b: c } }
",
    );
}

#[test]
fn a_comment_at_the_end_of_a_map_does_not_change_the_entries_before_it() {
    check(
        "a.scss",
        "$a: map.merge((
  \"b\": rgba(var(--#{$prefix}secondary-background-rgb), var(--#{$prefix}background-opacity)),
  c: (d: 1, // e
  ),

  // f
), $g);
$h: map.merge((a, b, // c
), (a: 1, b: 2 /* c */));
$i: (a, b, // c
);
$j: (a: 1, b: (c: 2), // d
);
$k: f($a, $b // c
);
$l: (a /* b */,);
$m: map.merge((a: 1 /* b */, c: 2), (d /* e */, f));
",
    );
}

#[test]
fn a_comment_at_the_end_of_a_list_does_not_keep_the_list_on_one_line() {
    check(
        "a.css",
        "a { font-family: Arial,Helvetica,sans-serif/*{b}*/; transition: a 1px, b(c, d) /* e */ !important; }
",
    );
}

#[test]
fn the_parameters_that_prettier_reads_as_text_are_kept_as_written() {
    check(
        "a.scss",
        "@layer   base,components  ,  utilities;
@layer   a.b{ a { b: c } }
@keyframes   \"a\" { to { b: c } }
@custom-selector   :--a   b>c,d   e;
@media print, screen and   #{$query}, (min-width:1px) and (max-width : 10PX) { a { b: c } }
@media #{$a-query-with-a-name-that-is-long}, #{$another-query-with-a-name-that-is-long}, print { a { b: c } }
",
    );
    check(
        "a.less",
        "@keyframes ~\"@{prefix}-a\" { to { b: c } }
@layer a,b;
",
    );
}

#[test]
fn a_media_feature_keeps_the_spaces_of_its_value() {
    check(
        "a.css",
        "@media (100PX<=WIDTH<=200.0px) and (  height   >  1em  ) { a { b: c } }
@media (min-aspect-ratio:16/9),(max-aspect-ratio:16  /  9),(min-width:calc( 1px + 2.0px )) { a { b: c } }
",
    );
    check(
        "a.scss",
        "@media (min-width:$a+1),(min-width:$a  +  1.50PX),(min-width: map.get($a,\"b\")) { a { b: c } }
",
    );
}

#[test]
fn a_line_break_in_a_function_of_a_grid_breaks_after_the_function() {
    check(
        "a.css",
        "a { grid-template-columns: max-content minmax(0,
    1fr) max-content;
  grid: auto-flow / repeat(2,
    1fr) auto;
  grid-template-rows: a minmax(0,1fr) b; }
",
    );
}

#[test]
fn an_extended_selector_with_an_interpolation_breaks_like_the_selector_of_a_rule() {
    check(
        "a.scss",
        "a {
  @extend #{\"%shared-placeholder-of-the-\" + $name-of-the-component + $suffix-of-the-placeholder} !optional;
  @extend .#{b(\"a\" ,'b')};
  @extend .a-#{$b},.c   !optional;
}
",
    );
}

fn check_kept(name: &str, text: &str) {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let actual = format_stdin(&rasp, &["fmt"], name, text);
    assert_eq!(String::from_utf8_lossy(&actual.stdout), text);
}

#[test]
fn a_list_in_parentheses_gets_no_comma_that_makes_it_another_list() {
    check_kept(
        "a.scss",
        "$shape: (
  corner: (
    28px 28px 0 0
  ),
  other: (
    28px 28px 0 0,
  ),
);
",
    );
}

#[test]
fn a_color_in_a_mixin_call_keeps_its_digits() {
    check_kept(
        "a.less",
        "a {
  .gradient(#5a8e00, 1);
}
",
    );
}

#[test]
fn a_comment_behind_the_last_entry_of_a_map_is_settled_at_once() {
    check_kept(
        "a.scss",
        "$sizes: map.merge(
  (
    small: 1px,
    large: 2px,
    // in px
  ),
  $more
);
",
    );
}

#[test]
fn a_position_written_on_two_lines_is_joined() {
    check(
        "a.css",
        "a:nth-child(n
 + 3), a:nth-child(+3n
 - 2), a:nth-last-of-type(  2N+1  ) { b: c }
",
    );
}

#[test]
fn the_query_of_at_root_is_printed_like_a_value() {
    check(
        "a.scss",
        "a { @at-root (without:  media) { b { c: d } } @at-root (  with :media rule  ) { b { c: d } } }
",
    );
}

#[test]
fn a_grid_keeps_its_lines_after_a_line_name_or_a_negative_number() {
    check(
        "a.css",
        "a { grid-template:
    [row1-start] \"header header\" 40px [row1-end]
    [row2-start]  \"main sidebar\" 1fr [row2-end]
    /  2fr 1fr;
  grid-template-columns: a -1px
    b -2px
    c;
  grid-template-columns: repeat(
      auto-fill,
      minmax(100px,1fr)
    ) b; }
",
    );
}

fn check_prints(name: &str, text: &str, expected: &str) {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for text in [text, expected] {
        let actual = format_stdin(&rasp, &["fmt"], name, text);
        assert_eq!(String::from_utf8_lossy(&actual.stdout), expected);
    }
}

#[test]
fn a_grid_that_is_too_long_is_settled_at_once() {
    check_prints("a.css", "a { grid-template-columns: [full-start] minmax(1rem, 1fr) [main-start] minmax(0, 62.5rem) [main-end] minmax(1rem, 1fr) [full-end]; }
@media print { a { grid-template-columns: repeat(auto-fill, minmax(var(--a-long-name-of-a-size), 1fr)) fit-content(20em) b !important; } }
", "a {
  grid-template-columns:
    [full-start] minmax(1rem, 1fr) [main-start] minmax(0, 62.5rem)
    [main-end] minmax(1rem, 1fr) [full-end];
}
@media print {
  a {
    grid-template-columns:
      repeat(auto-fill, minmax(var(--a-long-name-of-a-size), 1fr))
      fit-content(20em) b !important;
  }
}
");
}

#[test]
fn a_spaced_mixin_call_settles_at_once() {
    check_prints(
        "a.less",
        "a { .m (\"a\") }
b { .m   (\"a\")  ; .n (a
,b) ; .c   (\"1.0\",  2.0);; .d (scale(1.0), 0.0) !important; }
",
        "a {
  .m (\"a\");;
}
b {
  .m (\"a\");;
  .n (a
,b);;
  .c   (\"1.0\",  2.0);;
  .d (scale(1), 0) !important;
}
",
    );
}

#[test]
fn the_spaces_after_an_important_mark_are_copied() {
    check(
        "a.css",
        "a { color: red !important
  ;
  b: c!important  ; d:e ! important }
b { --a:red !important ; --b:c !important  }
",
    );
}

#[test]
fn an_important_mark_in_a_variable_is_set_off() {
    check(
        "a.scss",
        "$a:1px b!important;
$b:1px b! important;
$c:a b!IMPORTANT ;
",
    );
}

#[test]
fn a_call_after_a_division_stays_a_call() {
    check_prints("a.css", "a { border-radius:.5em/var(--a); font:.8em/var(--lh) a; line-height:.875rem/calc(1.25/.875); width:calc(.5em/calc(1px + 2px)); }
", "a {
  border-radius: 0.5em / var(--a);
  font: 0.8em/var(--lh) a;
  line-height: 0.875rem / calc(1.25 / 0.875);
  width: calc(0.5em / calc(1px + 2px));
}
");
}

#[test]
fn the_javascript_in_a_less_value_is_kept() {
    check(
        "a.less",
        "@a:~`\"@{b}\".split(/a,b|[+-]/)`;
@c:~`foo( 1,2 )`;
",
    );
}

#[test]
fn an_escaped_space_or_comma_is_part_of_its_word() {
    check_prints("a.css", "a { font-family:My\\ Font,Font\\ Awesome\\ 5; b:a\\,b; c:\\201C/d; e:a\\:b c\\ d \\201C /* f */ g; }
", "a {
  font-family: My\\ Font, Font\\ Awesome\\ 5;
  b: a\\,b;
  c: \\201C / d;
  e: a\\:b c\\ d \\201C /* f */ g;
}
");
}

#[test]
fn an_escaped_character_does_not_make_a_list() {
    check_prints(
        "a.scss",
        "$x:((b \\201C),c);
$y:(\\201C),b;
$z:join((\\201C),b);
",
        "$x: ((b \\201C), c);
$y: (\\201C), b;
$z: join((\\201C), b);
",
    );
}

#[test]
fn the_flag_of_an_attribute_is_not_part_of_its_value() {
    check(
        "a.less",
        "[a=b s] .@{c}, [a='b' S]>[c=d  i] .@{c} { d: e }
",
    );
}

#[test]
fn a_comment_between_the_conditions_of_supports_stays_there() {
    check("a.css", "@supports (not (-webkit-appearance:-apple-pay-button-with-a-name-that-is-longer-than-a-line-of-text))/* c */or (contain-intrinsic-size:1px) { a { b: c } }
@supports   not (a:b) /* e */ { a { b: c } }
");
}

#[test]
fn a_comment_between_the_words_of_a_value_stays_there() {
    check(
        "a.scss",
        "$m:a,b,/* c */;
@include a /* c */ ((b:1,c:2));
a { b:c /* d */ e; f: g/* h */, i j; }
",
    );
}

#[test]
fn a_line_comment_behind_a_word_is_a_comment() {
    check_prints(
        "a.scss",
        "$a:f(g(b//l
) /* c */);
",
        "$a: f(
  g(
      b //l
    )
    /* c */
);
",
    );
}

#[test]
fn a_line_comment_before_a_flag_follows_the_value() {
    check(
        "a.scss",
        "$m:(a:b,c:d)/* c */ // d
!default;
$n: 1px // e
  !default;
",
    );
}

#[test]
fn a_line_comment_in_an_interpolation_keeps_its_line() {
    check_prints(
        "a.scss",
        "a { --a:#{$b // c
}; }
",
        "a {
  --a: #{$b // c
};
}
",
    );
}

#[test]
fn a_comment_inside_a_selector_function_is_kept() {
    check(
        "a.scss",
        "@supports selector(:nth-child(#{$n}n+1) /* c */) { a { b: c } }
@supports selector(a  > b /* c */) { a { b: c } }
",
    );
}

#[test]
fn a_comment_in_the_selector_of_at_root_is_kept() {
    check(
        "a.scss",
        "a { @at-root b /* c */ d,e { f: g } @at-root b, /* c */ d { f: g } }
",
    );
}

#[test]
fn a_comment_inside_an_important_mark_is_copied() {
    check(
        "a.scss",
        "a { b:c ! // d
 important; e:f!/* g */IMPORTANT; h:i j,k ! /* l */ important }
",
    );
}

#[test]
fn a_word_before_a_parenthesis_does_not_become_a_call() {
    check_prints(
        "a.scss",
        "@function f($a) { @return a   (b, c); }
@while f ($a) { b: c }
@debug a (b);
@include a (b);
",
        "@function f($a) {
  @return a (b, c);
}
@while f ($a) {
  b: c;
}
@debug a (b);
@include a(b);
",
    );
}

#[test]
fn a_line_comment_before_the_arguments_of_an_include_is_settled_at_once() {
    check(
        "a.scss",
        "@include a.b // l
 (
      (
        \"button-background-with-a-long-name\": #{cv.get(\"button-hover-background-with-a-long-name\")},
        \"button-border\": #{cv.get(\"button-hover-border\")},
      )
    );
",
    );
}

#[test]
fn the_comma_of_a_list_with_one_entry_is_kept() {
    check_prints(
        "a.scss",
        "$x:a,;
@function f($a) { @return $a,; }
@debug a,;
$y:(,);
",
        "$x: a,;
@function f($a) {
  @return $a,;
}
@debug a,;
$y: (,);
",
    );
}

#[test]
fn the_last_comma_of_a_css_value_is_kept() {
    check_prints("a.css", "a { --shadows:0 0 1px red,; --b:c,d , ; e:env(f,) ,!important; g:rgb(1,2,3,); h:a\\:b c\\ d,e, }
@supports (a:b,) { a { b: c } }
", "a {
  --shadows: 0 0 1px red,;
  --b: c, d,;
  e: env(f,), !important;
  g: rgb(1, 2, 3,);
  h:
    a\\:b c\\ d,
    e,;
}
@supports (a: b,) {
  a {
    b: c;
  }
}
");
}

#[test]
fn the_last_comma_of_a_custom_property_is_kept() {
    check_prints(
        "a.scss",
        "a { --a:b,; --c:f(d,); e:f,; }
",
        "a {
  --a: b,;
  --c: f(d,);
  e: f;
}
",
    );
}

#[test]
fn the_words_in_a_url_are_not_joined() {
    check_prints(
        "a.scss",
        "a { b:url($a $b) }
",
        "a {
  b: url($a $b);
}
",
    );
}

#[test]
fn a_url_in_capitals_or_after_an_operator_is_kept() {
    check_prints("a.css", "a { b:URL(data:image/png;base64,iV/+A==); c:d/url(data:image/png;base64,iV/+A==); e:-url(//f.g/h); i:asset-url(\"a/b.png\"),url( a.png ) }
", "a {
  b: URL(data:image/png;base64,iV/+A==);
  c: d/url(data:image/png;base64,iV/+A==);
  e: -url(//f.g/h);
  i: asset-url(\"a/b.png\"), url(a.png);
}
");
}

#[test]
fn two_slashes_do_not_become_a_comment() {
    check_prints(
        "a.css",
        "a { b:/ / c; d:/ /* e */ f; g:h(/ / i) }
",
        "a {
  b: / / c;
  d: / /* e */ f;
  g: h(/ / i);
}
",
    );
}

#[test]
fn a_sign_stays_at_its_number() {
    check_prints(
        "a.css",
        "a { b:a +2px; c:f(a) +.5em g; d:- e(f); g:# h; i:calc(1px +2px); j:1px +2px 3px }
",
        "a {
  b: a +2px;
  c: f(a) +0.5em g;
  d: - e(f);
  g: # h;
  i: calc(1px +2px);
  j: 1px +2px 3px;
}
",
    );
}

#[test]
fn a_sign_after_a_word_stays_at_its_number_in_less() {
    check_prints(
        "a.less",
        "a { b:@a +2px; c:f(1) +1, 2; d:f(1)+1, 2 }
",
        "a {
  b: @a +2px;
  c:
    f(1) +1,
    2;
  d:
    f(1) + 1,
    2;
}
",
    );
}

#[test]
fn the_dots_after_a_number_are_kept() {
    check_prints(
        "a.less",
        ".a(@a:1...) { b: c }
.b(1...) { c:d(2...) }
",
        ".a(@a:1...) {
  b: c;
}
.b(1...) {
  c: d(2...);
}
",
    );
}

#[test]
fn a_class_before_a_nested_block_is_not_split() {
    check(
        "a.scss",
        "a { bottom: 0   .5
  .b { c: d } e: f.g { c: d } }
",
    );
}

#[test]
fn a_comment_directly_behind_a_map_is_settled_at_once() {
    check(
        "a.scss",
        "$s: (a: 1px)/* c */;
$t: f(a: b)/* c */;
",
    );
}

#[test]
fn a_comment_of_several_lines_counts_with_its_whole_text() {
    let comment = "/**
   * The margin between the label and
   * the checkbox should be on the bottom */";
    let rule = format!(
        "a {{ transform: scale(0.75); {comment}
  color: red; {comment}
  transform: translate(1px, 2px) scale(0.75); /* two
 lines */
  width/* c
  d */ : calc(1px + 2px * 3); margin: calc(1px) 2px {comment} 3px }}
"
    );
    check("a.css", &rule);
    check(
        "a.scss",
        &format!(
            "$a: f(1px); {comment}
$m: (a: 1px, b: 2px {comment});
a {{ @include b(1px); {comment}
@include c($d); /* two
 lines */ }}
"
        ),
    );
    check(
        "a.less",
        &format!(
            "@a: f(1px); {comment}
a {{ .b(1px); {comment}
}}
"
        ),
    );
    check(
        "a.js",
        &format!("const a = styled.div`\ntransform: scale(0.75); {comment}\ncolor: red;\n`;\n"),
    );
    check(
        "a.md",
        &format!("```css\na {{ transform: scale(0.75); {comment}\n  color: red }}\n```\n"),
    );
}

#[test]
fn a_long_comment_behind_a_grid_stays_on_its_line() {
    check(
        "a.css",
        "a { grid-template-areas: \"a b\" \"c d\" /* a comment that is much longer than the line has room for */; }
b { grid-template-areas: \"a b\" /* a comment that is much longer than the line has room for */ \"c d\"; }
",
    );
}

#[test]
fn a_line_comment_below_an_open_less_declaration_moves_up() {
    check(
        "a.less",
        "a { b: c
  // d
}
@media print { e: f(g)

  // h
}
i { j: k;
  // l
}
",
    );
    check_prints(
        "a.less",
        "a { b: c
  // d
  // e
}
f { g: h
  // i;
}
",
        "a {
  b: c;
  // d
  // e
}
f {
  g: h;
  // i;
}
",
    );
}

#[test]
fn an_ignore_comment_on_the_line_before_counts() {
    check(
        "a.scss",
        "a{b:c; /* prettier-ignore */ d  :  e;  f  : g} /* prettier-ignore */ h , i{j : k}
$l:m; // prettier-ignore
$n  : o;
",
    );
}

#[test]
fn a_block_comment_between_any_two_parts_of_a_value_is_one_of_them() {
    let comment = "/* a comment that needs most of the room on one line of the file */";
    check(
        "a.scss",
        &format!(
            "$map: (a: {comment} 1, b /* c */ : 2, c: (d /* e */ : 1));
a {{ @include {comment} foo($a, $b); @include foo {comment}; @include {comment} foo();
b: \"x\" + {comment} $c + \"y\"; d: 1px + 2px {comment} * 3; }}
@mixin {comment} foo($a, $b) {{ c: d }}
"
        ),
    );
    check(
        "a.css",
        &format!(
            "a {{ width: calc(1px {comment} + 2px * 3); color: rgb(1 2 3 {comment} / 50%); }}
@supports {comment} (display: grid) and (not (color: red)) {{ a {{ b: c }} }}
"
        ),
    );
    check_prints(
        "a.scss",
        "a { font: 12px/ /* c */ 1.5 \"A\"; }
@mixin/* c */ foo// a
 ($b, $c) { d: e }
",
        "a {
  font: 12px / /* c */ 1.5 \"A\";
}
@mixin /* c */ foo // a
  ($b, $c) {
  d: e;
}
",
    );
}

#[test]
fn a_comment_in_a_style_element_counts_with_its_whole_text() {
    let comment = "/**
   * The margin between the label and
   * the checkbox should be on the bottom */";
    let style = format!(
        "<style>
a {{ transform: scale(0.75); {comment}
  color: red; transform: translate(1px, 2px) scale(0.75) {comment}; }}
@media print {{ a {{ margin: calc(1px) 2px {comment} 3px }} }}
</style>
"
    );
    check("a.html", &style);
    check("a.vue", &format!("<template><p>a</p></template>\n{style}"));
    check(
        "a.html",
        "<p style=\"color: red; margin: 0\">a</p>
<style>
@media print { a { color: red } }
b { margin: 0 }
</style>
",
    );
}

#[test]
fn the_address_of_a_url_next_to_an_escape_stays() {
    check_kept(
        "a.css",
        "a {
  b: (a\\ b url(#FFF) 1px);
  c: (a\\ b URL(#ABC) url(1.50/2.0.png));
}
",
    );
}

#[test]
fn an_elseif_keeps_its_name() {
    check(
        "a.scss",
        "@if $a {b: c} // d

@elseif $b==$c+1 {e: f} /* g */ @elseif ($h) {i: j}
a { @if $a {b: c} @elseif map-get($a,\"b\")>1 {d: e} @elseif $b // c
 {d: e} @else if $c {f: g} @else {h: i} j: k }
",
    );
}

#[test]
fn a_no_break_space_is_part_of_its_name() {
    check_kept(
        "a.scss",
        "$a: 1px\u{a0};
$b: \u{3000}b !default;
.a {
  margin: 1px\u{a0};
  --x: \u{a0}b;
  --y: {
    a: b\u{a0};
  };
  b: (\u{a0}a\u{a0});
  @include m\u{a0};
}
@foo a\u{3000};
",
    );
    check_kept("a.less", "@a: \u{a0}1px;\n.a {\n  .m(\u{a0}b\u{a0});\n}\n");
}

#[test]
fn a_prefix_after_a_comment_stays_a_prefix() {
    check_kept(
        "a.scss",
        "@forward \"a\" as /* c */ b-* show c, d;
@forward \"b\" as // c
  d-*;
",
    );
}

#[test]
fn a_selector_after_a_space_stays_as_it_is_in_supports() {
    check_prints(
        "a.css",
        "@supports not selector ( :focus-visible ) {}
@supports (a:b) and selector (a:is(.b,c)) {}
",
        "@supports not selector (:focus-visible) {
}
@supports (a: b) and selector (a:is(.b,c)) {
}
",
    );
}

#[test]
fn an_escaped_character_is_part_of_its_word() {
    let long = "1.50,".repeat(2000);
    check_prints(
        "a.css",
        &format!(
            "a {{
  b: (c\\:d url(data:image/png;base64,iV/+A==));
  c: (a\\ b url(data:,1.50,2.0) 1.50);
  d: a\\gc d e;
  e: \\e005 c 1.50 \\e005  c \\e005 /* f */;
  f: g\\ ;
  h: g\\ !important;
  i: u\\72l(data:,1.50,2.0) \\31 .50 a\\,b;
  j: url(a\\)b\\ );
  k: a\\31  b \\31  2 \\3a  c;
}}
b {{ c: (a\\ b,{long}d) }}
"
        ),
        &format!(
            "a {{
  b: (c\\:d url(data:image/png;base64,iV/+A==));
  c: (a\\ b url(data:,1.50,2.0) 1.5);
  d: a\\gc d e;
  e: \\e005 c 1.5 \\e005  c \\e005 /* f */;
  f: g\\ ;
  h: g\\ !important;
  i: u\\72l(data:,1.50,2.0) \\31 .50 a\\,b;
  j: url(a\\)b\\ );
  k: a\\31  b \\31  2 \\3a  c;
}}
b {{
  c: (
    a\\ b,
{}    d
  );
}}
",
            "    1.5,\n".repeat(2000)
        ),
    );
    check_kept(
        "a.scss",
        "a {
  b: f(a\\31  $b) a\\31  (c) a\\31  + b;
  d: a\\31 $b a\\31  #{$c} a\\31  #fff a\\31 / 2;
  margin: some-long-word another-long-word another-long-word
    a-long-word-here-\\31 (b);
}
",
    );
}

#[test]
fn a_comment_before_the_end_of_a_variable_is_settled_at_once() {
    check_prints(
        "a.scss",
        "$l: b // c
, // d
;
$l: b // c
, d // e
, // f
;
a {
  $heading-divider-padding-bottom: string.unquote('calc(5px + 0.1em)')  // it's
  !default;
}
",
        "$l: b,; // c
// d
$l:
  b,
  // c
  d; // e
// f
a {
  $heading-divider-padding-bottom: string.unquote(
    \"calc(5px + 0.1em)\"
  ) !default; // it's
}
",
    );
}

#[test]
fn a_comment_after_a_flag_shares_the_line_of_the_next_one() {
    check(
        "a.scss",
        "$a: 8px // b
  !default;/* c */
$d: 8px // e
  !default; // f
",
    );
}

#[test]
fn a_media_query_is_printed_word_by_word() {
    check(
        "a.css",
        "@media screen and (min-width: 0\\0 ) {}
@media ONLY Screen AND (Color) , Print{}
@media a, /* c */ f(b){}
@media a/* c */and (b:1.0PX/* d */){}
@media ( 400px <=  Width  <= 700.0px ),(-moz-a: \"b\") {}
@media screen and(max-width:1.0px){}
@media ((a : b) and (c : d)),(a:é ü){}
@custom-media  --A  (min-width:1px) , (b);
",
    );
    check(
        "a.scss",
        "@media ($a:$b){}
@media a, /* c */ f(b){}
@media screen and ($Aa+1:2.0px){}
",
    );
    check(
        "a.less",
        "@media (@a:@b){}
@media a, /* c */ f(b){}
@media @Phone and (min-width:(@a + 1.0)) , @c{}
",
    );
}

#[test]
fn an_import_is_printed_like_a_value() {
    for name in ["a.css", "a.scss", "a.less"] {
        check(
            name,
            "@import \"a\" ONLY Screen AND (Color:RED) , PRINT;
@import url(a) LAYER(b) SUPPORTS(Display:Grid) Screen and (MIN-WIDTH <= 100px);
@import url(\"../common/buttons/ButtonColorButtons.css\")
  url(\"../common/buttons/ButtonColorButtons.css\");
@import url(\"chrome://communicator/skin/\") screen and (orientation:landscape), projection, tv;
",
        );
    }
}

#[test]
fn the_javascript_of_a_less_value_is_kept() {
    check(
        "a.less",
        "@a:~`'a' + 1`;
@b: ~`'a'+1` 1.50px;
a{b:~`'a;}' + 1`; c:~`\"b\" + c` !important;d:f(~`\"a\"  + 1`, 1.50)}
",
    );
}

#[test]
fn a_raw_less_variable_is_printed_like_a_value() {
    check(
        "a.less",
        "@g: -moz-linear-gradient ( top, red 0%, blue 100% );
@h: ( b , c);
@i: a ( b , c) d;
",
    );
}

#[test]
fn an_empty_less_variable_has_one_space() {
    check(
        "a.less",
        "@a:;
@b :   ;
@c:/* c */;
a{@d:;e:f}
",
    );
}

#[test]
fn important_stays_glued_to_a_less_variable() {
    check(
        "a.less",
        "a{b:@c!important;d:1.50 @c!IMPORTANT ;e:(@c)!important;f:@c/2!important;--x:@c! important}
",
    );
}

#[test]
fn a_raw_custom_property_is_printed_like_a_value() {
    for name in ["a.css", "a.less"] {
        check(
            name,
            "a{--x:( a , b )}
a{--x: ( a b );--y:a( a , b )  c}
",
        );
    }
    for name in ["a.css", "a.scss", "a.less"] {
        check(
            name,
            "a{--x:/* c */}
a{--x: /* c *//* d */}
a{--x:a

 /* c */

 /* d */
}
",
        );
    }
}

#[test]
fn the_semicolon_stays_out_of_the_comment_of_a_custom_property() {
    check_kept(
        "a.scss",
        "a {
  --x: b // c
  ;
  --y: b // d
  !important;
  --z: url(//a);
}
",
    );
}

#[test]
fn a_mixin_call_with_a_string_behind_a_space_ends_in_two_semicolons() {
    check(
        "a.less",
        "a{.m (\"a\");.n (1);.o ('b' , 1.50);c:d}
#ns > .m (\"a\");
a{.m (\"a\") !important;.m(\"a\");}
",
    );
}

#[test]
fn the_arguments_of_any_pseudo_class_are_a_selector_list() {
    for name in ["a.css", "a.scss", "a.less"] {
        check(
            name,
            "a:lang(en,fr):not(b,c) d:Lang( 'e' , F)>g{b: c}
a:foo(a+b,b>c){b: c}
a::highlight(a,b){b: c}
a:lang(\\*-Latn,fr){b: c}
",
        );
    }
}

#[test]
fn a_range_of_languages_is_a_selector() {
    check_kept(
        "a.scss",
        "a:lang(*-Latn) {
  b: c;
}
",
    );
}

#[test]
fn a_comment_before_the_arguments_of_an_include_stays_there() {
    check(
        "a.scss",
        "@include x // c
((a: b));
a{@include x // c
($a, $b);
b:c}
@include x // c
// d
($a) { b: c }
",
    );
}

#[test]
fn a_mixin_call_with_a_comment_is_kept() {
    check(
        "a.less",
        "a{.m(1.50, /* c */ 2.0px);.n('a', /* c */ #FFF) !important;}
a{.m(1.50, // c
2.0px);}
",
    );
}

#[test]
fn a_line_comment_between_the_words_of_a_value_stays_there() {
    check(
        "a.scss",
        "$l: (a b // d
 c);
$m: (e, a b // d
 // e
 c);
a{b: (a + b // d
 c);}
@if $a
// c
and $b { c: d }
@if $a and ($b // c
 == $c) { c: d }
@else if $a
// c
or $b { c: d }
@while $a // c
< $b { c: d }
",
    );
}

#[test]
fn a_calculation_on_the_next_line_of_a_grid_starts_a_line() {
    check(
        "a.scss",
        "a { grid: f(1) (
 $a + 1);
}
a { grid: f(1) ($a
 + 1) c;
}
a { grid-template-columns: a (
 $a + 1) c;
}
",
    );
}

#[test]
fn a_comment_in_the_parentheses_of_a_less_value_stays_there() {
    check(
        "a.less",
        r"a{b:x (/* c */ URL(x))}
a{b:(/* c */ f(x)) `x`}
a{b:(/* c */ f(x)) \31 0}
a{b:x (// c
 URL(x))}
a{b:(// c
 f(x)) `x`}
",
    );
}

#[test]
fn a_query_behind_a_comment_of_its_own_line_stays_on_the_line() {
    for file in ["a.css", "a.scss", "a.less"] {
        check(
            file,
            "@media (a: 1px
/* c */), print and (b:c), screen and (min-width: 10px) and (orie: e) {a{b:c}}
@media (a: 1px
/* c */), print and (b:c), screen and (min-width: 100000000px) and (orie: e) {a{b:c}}
",
        );
    }
}

#[test]
fn a_comment_before_a_semicolon_keeps_the_spaces_of_prettier() {
    for file in ["a.css", "a.scss", "a.less"] {
        check(
            file,
            "a{ color: red !important /* c */ ; b: c !important/* c */;}
a{ color: red !important
   /* c */
; }
",
        );
    }
    check(
        "a.less",
        "@a: 1.50px  'a',b  +  c   /* c */  ;
@b: 1px
/* c */;
@c: { b: c; } /* c */ ;
@d: { b: c; }
/* c */
;
a{ .b /* c */;.c; .d
/* c */
/* e */ !important; }
",
    );
}

#[test]
fn a_long_line_comment_between_words_stays_on_its_line() {
    for file in ["a.scss", "a.less"] {
        check(
            file,
            "a{padding: a-word-of-a-value // a long comment that takes up quite some room and more
 2 another-word;}
",
        );
    }
}

#[test]
fn a_string_behind_an_escaped_comma_has_a_space() {
    check(
        "a.css",
        "a{b:\\,'x';}
",
    );
}

#[test]
fn a_selector_after_a_comment_stays_as_it_is_in_supports() {
    check_prints(
        "a.css",
        "@supports not selector/* c */(:dir(rtl)){a{b:c}}
",
        "@supports not selector /* c */ (:dir(rtl)) {
  a {
    b: c;
  }
}
",
    );
}

#[test]
fn a_raw_less_variable_without_a_semicolon_is_printed_like_a_value() {
    check(
        "a.less",
        "a{@a: x  ==}
b{@b: calc(@c -   @d * 2)? }
@e: rgba(1,2,3,0.70)(26px,18px)
",
    );
}

#[test]
fn an_open_parenthesis_does_not_repeat_the_semicolon() {
    check_prints(
        "a.less",
        "@a::(\"b\";",
        "@a::(\"b\";
",
    );
    check_prints(
        "a.less",
        "@a: b [ c;",
        "@a: b [ c;
",
    );
    check_prints(
        "a.css",
        "@-moz-document url-prefix( {
  b: c;
}
",
        "@-moz-document url-prefix( {
  b: c;
};
",
    );
}

#[test]
fn a_mixin_call_with_a_space_before_the_semicolon_has_plain_numbers() {
    check_prints(
        "a.less",
        "a{.m (scale(0.0), 0) ;.m   ('a', 1.0) ;.m (\"b\", 1.0);.m (\"c\", 1.0)}
",
        "a {
  .m (scale(0), 0);;
  .m (\"a\", 1);;
  .m (\"b\", 1.0);;
  .m (\"c\", 1);;
}
",
    );
}

#[test]
fn a_line_comment_inside_a_mixin_call_does_not_change_its_end() {
    check(
        "a.less",
        "a{.m ( // c
top, 1);.m(a // d
) !important;}
",
    );
}

#[test]
fn a_comment_of_an_import_is_kept() {
    for file in ["a.css", "a.scss"] {
        check(
            file,
            "@import /* c */url(./a.css) // d
print;
@import /* e */ \"a\" /* f */ layer( /* g */ b);
",
        );
    }
}

#[test]
fn the_line_break_after_two_slashes_in_css_stays() {
    check(
        "a.css",
        "a {
  content: //
\"V\";
  margin: -0.5rem //
  -1rem;
  color: rgba(0,0, // c

0,0) !important;
  transform: a(-100%,0 // d
) b(30deg);
}
",
    );
    check_prints(
        "a.css",
        "a { font: normal // 1.21em a, b;
 c: d(0% //
 , 1) }
",
        "a {
  font:
    normal / /1.21em a,
    b;
  c: d(0% / /, 1);
}
",
    );
}

#[test]
fn a_number_with_more_than_one_dot_stays_as_it_is() {
    check_prints(
        "a.less",
        "@version: 1.10.0;
",
        "@version: 1.10.0;
",
    );
    check_prints(
        "a.scss",
        "$version: 5.0.10;
",
        "$version: 5.0.10;
",
    );
    check_prints(
        "a.css",
        "a { b: 1.0.0; c: 10.20.30.40 }
",
        "a {
  b: 1.0.0;
  c: 10.20.30.40;
}
",
    );
}

#[test]
fn an_unclosed_comment_gets_no_line_break_on_every_run() {
    for name in ["a.css", "a.scss", "a.less"] {
        check_prints(name, "a{b:c}\n/* d\n", "a {\n  b: c;\n}\n/* d\n");
    }
}

#[test]
fn a_semicolon_behind_an_escaped_one_stays() {
    check(
        "a.css",
        "@foo a\\;;
.b{c:d}
",
    );
}

#[test]
fn the_query_of_at_root_stays_as_written_next_to_a_comment() {
    check(
        "a.scss",
        "@at-root (without:media) /* c */ {a{b:c}}
@at-root /* c */ (without:media) {a{b:c}}
",
    );
}

#[test]
fn many_slashes_on_one_line_take_no_quadratic_time() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let text = format!("a{{b:{}a}}", "a // ".repeat(100_000));
    let started = std::time::Instant::now();
    let printed = format_stdin(&rasp, &["fmt"], "a.css", &text);
    assert_eq!(
        printed.stdout.iter().filter(|&&byte| byte == b'a').count(),
        100_002
    );
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn the_empty_fallback_of_var_stays_in_composes() {
    check(
        "a.css",
        "a { composes: var(--a,) }
",
    );
}

#[test]
fn the_semicolon_in_a_custom_property_block_stays_in_front_of_a_line_comment() {
    check(
        "a.scss",
        "a{--x:{a:b // c
;c:d}}
",
    );
    check(
        "a.less",
        "a{--x:{a:b
// c
;c:d}}
",
    );
    check(
        "a.scss",
        "a{--x:{a:url(\"//d\") ;c:url(//d) ;e:\"f // g\"}}
",
    );
    check(
        "a.scss",
        "a{--x:{// c
;c:d}}
",
    );
}

#[test]
fn the_conditions_of_a_guard_split_where_prettier_does() {
    check(
        "a.less",
        "a when (@a = b), not (@a > 1.50) { c: d }
.m(@a) when (@a),   not (@b) { c: d }
.m(@a; @b) when (default()), not (@b > 1.50) and (@c),(@d) { c: d }
",
    );
    check(
        "a.less",
        ".m(@a) when (@a = 1.0) /* c */ { c: d }
",
    );
}

#[test]
fn many_empty_lines_in_a_less_variable_take_no_quadratic_time() {
    let started = std::time::Instant::now();
    check_prints(
        "a.less",
        &format!("@a: b: {}c;", "\n".repeat(300_000)),
        "@a: b: c;\n",
    );
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn a_semicolon_in_an_address_a_string_or_a_comment_ends_no_declaration() {
    check(
        "a.scss",
        "a {
  --x: {
    c: url(a/b//c.png);
  }
}
",
    );
    check(
        "a.scss",
        "a{--x:{c:url(data:image/png;base64,iVBORw0KGgo=);d:e}}
",
    );
    check(
        "a.less",
        "a{--x:{c:\"d;e//f\";g:h}}
",
    );
    check(
        "a.css",
        "a{--x:{c:d;/* e; // f */g:h}}
",
    );
}

#[test]
fn a_line_break_in_less_parentheses_breaks_nothing_around_it() {
    check(
        "a.less",
        ".a (@b: 1px,
    @c: 2px) { a: b }
.a when (@b
= c) { a: b }
.a .c when (@b
= c), (@d) { a: b }
",
    );
}

#[test]
fn a_media_query_with_interpolations_is_printed_as_written() {
    check("a.scss", "@media not #{$q} and (min-width: #{$w}) { a { b: c; } }
@media screen and (max-width:#{$a}) #{$b} { a { b: c; } }
@media $var and (min-width: #{$a}px) { a { b: c; } }
@media (a: #{$v}) and not (b) { a { b: c; } }
@media #{$a} #{$b} and (min-width: 100px) and (max-width: 200px) and (orientation: landscape) { a { b: c; } }
");
    check("a.less", "@media only screen and @phone-landscape and (max-width: @screen-lg-max) and (orientation: landscape) { a { b: c } }
");
}

#[test]
fn a_less_interpolation_in_a_custom_property_is_no_block() {
    check(
        "a.less",
        "a { --x: @{c}  .5; --y: a   @{b}; }
",
    );
}

#[test]
fn an_address_in_parentheses_keeps_the_value_as_written() {
    check(
        "a.scss",
        "$a: (b: url(http://c), d:   e);
$a: f(url(//c.d),1.0   \"x\");
$a: url(http://c)   d;
@include a(url(http://c),1.50);
a { b: image-set(url(//a.b)   1x,
    c 2x); }
@if   f(url(http://c),d) { a { b: c } }
",
    );
    check(
        "a.less",
        "a { b: image-set(url(//a.b)   1x, c   2x); }
",
    );
    check(
        "a.css",
        "a { b: image-set(url(//a.b)   1x, c   2x); }
",
    );
}

#[test]
fn a_filter_in_a_variable_stays_as_it_is() {
    check(
        "a.scss",
        "$f: progid:DXImageTransform.Microsoft.Alpha(Opacity=50);
",
    );
    check_prints(
        "a.less",
        "@f:progid:DXImageTransform.Microsoft.Alpha(Opacity=50);
",
        "@f: progid:DXImageTransform.Microsoft.Alpha(Opacity=50);
",
    );
}

#[test]
fn a_comment_behind_a_bare_content_rule_closes_no_block() {
    check_prints(
        "a.scss",
        "@mixin foo {
  @content // c
}
@mixin bar { &:hover { @content /* c */ } }
",
        "@mixin foo {
  @content; // c
}
@mixin bar {
  &:hover {
    @content; /* c */
  }
}
",
    );
}

#[test]
fn a_comment_inside_the_name_of_an_include_is_written_once() {
    check_prints(
        "a.scss",
        "@include // c0
 tools // c1
.layer(\"core.base\");
",
        "@include // c0
  tools // c1
.layer(\"core.base\");
",
    );
}

#[test]
fn a_pseudo_class_in_supports_keeps_its_colon_behind_a_line_comment() {
    check_prints(
        "a.scss",
        "@supports selector // c0
(:focus-visible) { a { b: c } }
",
        "@supports selector // c0
  (:focus-visible) {
  a {
    b: c;
  }
}
",
    );
}

#[test]
fn operators_that_change_their_meaning_together_stay_apart() {
    check_prints(
        "a.scss",
        "a {
  font: 12px/ // size
    1.5 a, b;
}
",
        "a {
  font:
    12px/ // size
    1.5 a,
    b;
}
",
    );
    check_prints(
        "a.scss",
        "a{b:min($d % +2px, 1px)}
",
        "a {
  b: min($d % +2px, 1px);
}
",
    );
    check_prints(
        "a.less",
        "a{b:fn(1px)+-(@b * 2)}
",
        "a {
  b: fn(1px) + -(@b * 2);
}
",
    );
}

#[test]
fn a_comparison_that_touches_a_number_is_no_function() {
    check(
        "a.scss",
        "$a: 1px==($c);
$total: 100==($some-long-variable-name-number-one + $another-long-variable-name-two) * 3;
",
    );
}

#[test]
fn several_selectors_of_an_extend_stand_on_their_own_lines() {
    check("a.less", ".c { &:extend(.d all,.e , .f > .g); &:extend(.d); }
.c { &:extend(.ddddddddddddddddddddddddddddddddddd .fffffffffffffffffffffffffffffffff .gggggggggggggg all); }
");
    check_prints(
        "a.less",
        ".c { &:extend(/* a */ .d, .e all); &:extend(.d, // b
 .e); }
",
        ".c {
  &:extend(/* a */ .d, .e all);
  &:extend(.d, // b
 .e);
}
",
    );
}

#[test]
fn a_space_behind_an_escape_breaks_the_list() {
    check(
        "a.css",
        "a{font-family:\\5FAE\\8F6F \\96C5\\9ED1 , Arial;b:\\5FAE x;c:\\5FAE, x}
",
    );
}

#[test]
fn a_calculation_behind_a_short_value_of_a_grid_stands_on_its_own_line() {
    check_prints("a.scss", "a{grid-template-columns: 1fr ($container-max-width - ($grid-gutter-width * 2) - $sidebar) 1fr;}
", "a {
  grid-template-columns:
    1fr
    ($container-max-width - ($grid-gutter-width * 2) - $sidebar)
    1fr;
}
");
}

#[test]
fn a_comment_behind_a_dot_division_stays_a_block_comment() {
    check_prints(
        "a.less",
        "a{b:(@a .//* c
 x */ 2)}
",
        "a {
  b: (@a ./ /* c
 x */ 2);
}
",
    );
}
