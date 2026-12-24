#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const WORDS: &str = "a {
  --a: one bg-$two-three py-.5;
  --a: $a;
  --a: a$b a-$b-c $a$b;
  --a: 1$a 1px$a 10%$a;
  --a: #fff$a $a#fff;
  --a: a#b #a#b a#fff #fff#fff 1px#FFF;
  --a: a $b $a #fff 1px #fff;
  --a: fn($a) fn(a$b, c-$d);
  color: one bg-$two-three;
  color: a$b a-$b-c $a$b 1$a 1px$a;
  color: a#b 1px#fff #fff $a;
}
";

const SCSS: &str = "a {
  --a: a#{$b}-$c;
  --a: 10%b 10% b;
  color: $a(1) $a (1);
  color: a&b;
  color: 10%b 10% b;
}
$x: a-$b-c $a$b;
";

const LESS: &str = "a {
  --a: a%b;
  color: $a(1) $a (1);
  color: a%b;
  color: a % b;
  color: 10%b 10% b;
}
";

const TIGHT: &str = "a {
  width: 100%#{ $x };
  color: 100%#{if($i,' !important','')};
  b: $a(1,2);
  b: 10px#{ $y }  2px;
}
";

const HASHES: &str = "a {
  color: #FFF$a;
  color: #FFF $a;
  color: #ABCDEF$b #FFF;
}
";

#[test]
fn a_dollar_or_a_hash_inside_a_word_gets_no_space() {
    assert_matches_prettier("words.css", WORDS);
    assert_matches_prettier("words.scss", WORDS);
    assert_matches_prettier("words.less", WORDS);
}

#[test]
fn words_of_scss_and_less_stay_in_one_piece() {
    assert_matches_prettier("scss.scss", SCSS);
    assert_matches_prettier("less.less", LESS);
}

#[test]
fn an_interpolation_or_a_call_after_a_word_is_formatted() {
    assert_matches_prettier("tight.scss", TIGHT);
}

#[test]
fn a_hash_before_a_variable_keeps_its_capitals() {
    assert_matches_prettier("hashes.css", HASHES);
    assert_matches_prettier("hashes.scss", HASHES);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [
        ("words.css", WORDS),
        ("words.scss", WORDS),
        ("words.less", WORDS),
        ("scss.scss", SCSS),
        ("less.less", LESS),
        ("tight.scss", TIGHT),
        ("hashes.css", HASHES),
    ] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
