#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "a  [**b c**], *d*
and [*k*][] and ![**i**] and [`x*`], *e*  f

- g  [__h__], __i__ *j*

[**b c**]: http://a.b
[*k*]: http://a.b
[__h__]: http://a.b
[**i**]: http://a.b
[`x*`]: http://a.b
";

#[test]
fn emphasis_in_a_reference_label_does_not_stop_the_paragraph() {
    assert_matches_prettier("input.md", SOURCE);
}

#[test]
fn a_reference_label_inside_strong_text_stays_as_written() {
    assert_matches_prettier(
        "input.md",
        "**[`_x_y.scss`][]** and **[`_x`][] a** *[`a_b_`][c]* **[_x_][]**\n\n[`_x_y.scss`]: /a\n[`_x`]: /b\n[c]: /c\n[_x_]: /d\n",
    );
}
