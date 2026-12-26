#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;

use formatted::formatted;

#[test]
fn a_space_between_a_textarea_and_the_tag_around_it_stays() {
    for (source, expected) in [
        (
            "<p>x<label>a <textarea name=\"a\"></textarea> </label>y</p>\n",
            "<p>\n  x<label>a <textarea name=\"a\"></textarea> </label>y\n</p>\n",
        ),
        (
            "x<span><textarea>a\nb</textarea></span>y\n",
            "x<span\n  ><textarea>\na\nb</textarea></span\n>y\n",
        ),
        (
            "<div> <textarea>a</textarea> </div>\n",
            "<div><textarea>a</textarea></div>\n",
        ),
    ] {
        assert_eq!(formatted("a.html", source), expected);
        assert_eq!(formatted("a.html", expected), expected);
    }
}

#[test]
fn a_line_break_reference_at_the_start_gets_no_second_line_break() {
    for source in [
        "<textarea>&#10;a\nb</textarea>\n",
        "<textarea>&#x00a;a\nb</textarea>\n",
        "<pre>&#xA;a\nb</pre>\n",
        "<textarea>&NewLine;a\nb</textarea>\n",
        "<textarea>\n&#10;a</textarea>\n",
        "<pre>\n&#10;a\nb</pre>\n",
    ] {
        assert_eq!(formatted("a.html", source), source);
    }
    assert_eq!(
        formatted("a.html", "<pre>&#100;a\nb</pre>\n"),
        "<pre>\n&#100;a\nb</pre>\n"
    );
}
