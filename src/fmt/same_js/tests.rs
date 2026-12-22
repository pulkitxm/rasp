use super::{Code, same, string_value};

const NO_FORMAT: super::FormatJs<'_> = &|_| None;

const SQUEEZED: super::FormatJs<'_> =
    &|code| Some(code.split_whitespace().collect::<Vec<_>>().join(" "));

fn assert_same(code: Code, before: &str, after: &str) {
    assert!(same(code, before, after, NO_FORMAT), "{before:?} {after:?}");
    assert!(same(code, after, before, NO_FORMAT), "{after:?} {before:?}");
}

fn assert_differs(code: Code, before: &str, after: &str) {
    assert!(
        !same(code, before, after, NO_FORMAT),
        "{before:?} {after:?}"
    );
    assert!(
        !same(code, after, before, NO_FORMAT),
        "{after:?} {before:?}"
    );
}

#[test]
fn quotes_around_the_same_value_are_no_change() {
    assert_same(Code::Expression, "t('a  b')", "t(\"a  b\")");
    assert_same(Code::Expression, r#"t("it's")"#, r"t('it\'s')");
    assert_same(Code::Expression, "({'a': 1})", "({ a: 1 })");
    assert_same(Code::Expression, "({2: 3})", "({ \"2\": 3 })");
    assert_differs(Code::Expression, "({a: 1})", "({ [\"a\"]: 1 })");
    assert_differs(Code::Expression, "({2.5: 3})", "({ \"25\": 3 })");
    assert_differs(
        Code::Expression,
        "({999999999999999999999: 1})",
        "({ \"999999999999999999999\": 1 })",
    );
    assert_eq!(string_value("\"x\"").as_deref(), Some("x"));
    assert_eq!(string_value("/* c */ \"x\""), None);
}

#[test]
fn a_string_with_another_value_is_a_change() {
    for (before, after) in [
        ("t('a  b')", "t('a b')"),
        ("t('a')", "t('A')"),
        ("t('ab')", "t('ba')"),
        ("t('a')", "t('a ')"),
        ("t('a')", "t(`a`)"),
        ("t('\\n')", "t('n')"),
        ("t('\\'')", "t('\"')"),
        ("t(`a  b`)", "t(`a b`)"),
        ("t(`a\n\nb`)", "t(`a\nb`)"),
        ("t(`a\n  b`)", "t(`a\nb`)"),
        ("t(`a${b}`)", "t(`a${ c }`)"),
        ("t(`\\u0041`)", "t(`A`)"),
        ("css`a  b`", "css`a b`"),
    ] {
        assert_differs(Code::Expression, before, after);
    }
}

#[test]
fn numbers_and_regexes_compare_by_value() {
    assert_same(Code::Expression, "0XAB + 1.50", "0xab + 1.5");
    assert_differs(Code::Expression, "10", "1");
    assert_differs(Code::Expression, "10", "10n");
    assert_differs(Code::Expression, "/a  b/", "/a b/");
    assert_differs(Code::Expression, "/a/g", "/a/i");
    assert_differs(Code::Expression, "/[ab]/", "/[ba]/");
}

#[test]
fn parentheses_without_meaning_are_no_change() {
    assert_same(Code::Expression, "(a) => a", "a => (a)");
    assert_same(Code::Expression, "(a * b) + c", "a * b + c");
    assert_differs(Code::Expression, "a * (b + c)", "a * b + c");
    assert_same(Code::Expression, "a && (b && (c && d))", "a && b && c && d");
    assert_same(Code::Expression, "a || (b || c && d)", "a || b || (c && d)");
    assert_differs(Code::Expression, "a && (b || c)", "(a && b) || c");
    assert_differs(Code::Expression, "a - (b - c)", "a - b - c");
    assert_differs(Code::Expression, "a && (b && c)", "a && c && b");
    assert_differs(Code::Expression, "(a?.b).c", "a?.b.c");
    assert_differs(Code::Expression, "(a, b)", "[a, b]");
}

#[test]
fn semicolons_and_trailing_commas_are_no_change() {
    assert_same(
        Code::Module,
        "export const a = [1, 2]",
        "export const a = [\n  1,\n  2,\n];;",
    );
    assert_differs(Code::Expression, "[1, , 2]", "[1, 2]");
    assert_differs(Code::Expression, "[1, ,]", "[1,]");
}

#[test]
fn names_and_order_are_compared() {
    for (before, after) in [
        ("a.b", "a.B"),
        ("ab", "ba"),
        ("f(a, b)", "f(b, a)"),
        ("({ a, b })", "({ b, a })"),
        ("({ a })", "({ a: b })"),
        ("a - b", "a + b"),
        ("a = b", "a == b"),
        ("() => ({})", "() => {}"),
        ("async () => 1", "() => 1"),
    ] {
        assert_differs(Code::Expression, before, after);
    }
    assert_differs(
        Code::Module,
        "import a from 'a'\nimport b from 'b'",
        "import b from 'b'\nimport a from 'a'",
    );
}

#[test]
fn comments_are_compared() {
    assert_same(Code::Expression, "/* a */ b", "/* a */\nb");
    assert_differs(Code::Expression, "/* a */ b", "b");
    assert_differs(Code::Expression, "/* a  b */ c", "/* a b */ c");
    assert_differs(Code::Expression, "/* a */ /* b */ c", "/* b */ /* a */ c");
    assert_differs(Code::Expression, "/* a */", "/* b */");
}

#[test]
fn markup_text_is_compared_as_it_is_shown() {
    assert_same(Code::Expression, "<p>a b</p>", "<p>\n  a\n  b\n</p>");
    assert_same(
        Code::Expression,
        "<p>a <b>c</b></p>",
        "<p>\n  a{\" \"}\n  <b>c</b>\n</p>",
    );
    for (before, after) in [
        ("<p>a <b>c</b></p>", "<p>a<b>c</b></p>"),
        ("<p>a  b</p>", "<p>a b</p>"),
        ("<p>\u{a0}a</p>", "<p>a</p>"),
        ("<p>&nbsp;a</p>", "<p> a</p>"),
        ("<p>a</p>", "<P>a</P>"),
        ("<p>a</p>", "<p>{'a'}</p>"),
    ] {
        assert_differs(Code::Expression, before, after);
    }
}

#[test]
fn attributes_are_compared_by_value() {
    assert_same(Code::Expression, "<a b='c  d' />", "<a b=\"c  d\" />");
    assert_same(Code::Expression, "<a b={'c'} />", "<a b=\"c\" />");
    assert_same(
        Code::Expression,
        "<a className=' b   c ' />",
        "<a className=\"b c\" />",
    );
    assert_same(Code::Expression, "<a b='\"' />", "<a b=\"&quot;\" />");
    for (before, after) in [
        ("<a b='c  d' />", "<a b='c d' />"),
        ("<a className='b c' />", "<a className='c b' />"),
        ("<a className='b c' />", "<a className='bc' />"),
        ("<a b={'&amp;'} />", "<a b='&amp;' />"),
        ("<a b='&amp;quot;' />", "<a b='&quot;' />"),
        ("<a b />", "<a b='' />"),
        ("<a b='1' c='2' />", "<a c='2' b='1' />"),
        ("<a {...b} c />", "<a c {...b} />"),
        ("<a b={`c  d`} />", "<a b={`c d`} />"),
    ] {
        assert_differs(Code::Expression, before, after);
    }
    assert_same(Code::Spread, "...a", " ...(a) ");
    assert_differs(Code::Spread, "...a", "...b");
}

#[test]
fn embedded_styles_and_queries_are_compared_once_formatted() {
    assert!(same(Code::Expression, "css`a:  b`", "css`a: b`", SQUEEZED));
    assert!(!same(
        Code::Expression,
        "css`a: ${b}`",
        "css`a: ${c}`",
        &|_| Some("css``".to_owned())
    ));
    assert!(!same(
        Code::Expression,
        "html`a:  b`",
        "html`a: b`",
        SQUEEZED
    ));
}

#[test]
fn code_that_does_not_parse_is_only_equal_to_itself() {
    assert!(same(Code::Expression, "a b", "a b", NO_FORMAT));
    assert_differs(Code::Expression, "a b", "a  b");
}
