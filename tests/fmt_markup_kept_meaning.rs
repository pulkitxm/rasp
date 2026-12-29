#![cfg(all(feature = "js", feature = "markup"))]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn format_ends(code: i32, name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{text}");
    String::from_utf8(output.stdout).unwrap()
}

fn format(name: &str, text: &str) -> String {
    format_ends(0, name, text)
}

fn assert_formats(name: &str, source: &str, expected: &str) {
    assert_eq!(format(name, source), expected);
    assert_eq!(format(name, expected), expected);
}

#[test]
fn an_html_comment_mark_in_an_expression_does_not_hide_the_rest_of_the_page() {
    for (source, expected) in [
        (
            "{a<!--}<div c=\"\"></div>\n",
            "{a<!--}\n<div c=\"\"></div>\n",
        ),
        ("{()=>n<!--()}\n", "{()=>n<!--()}\n"),
    ] {
        assert_eq!(format_ends(2, "a.svelte", source), expected);
        assert_eq!(format_ends(2, "a.svelte", expected), expected);
    }
    assert_formats(
        "a.vue",
        "<template>\n  <p :a=\"b<!--c\">{{ a<!--b }}</p>\n</template>\n<script lang=\"ts\"></script>\n",
        "<template>\n  <p :a=\"b < !--c\">{{ a < !--b }}</p>\n</template>\n<script lang=\"ts\"></script>\n",
    );
    assert_formats(
        "a.astro",
        "<p a={b<!--c}>{b<!--c}</p>\n",
        "<p a={b < !--c}>{b < !--c}</p>\n",
    );
}

#[test]
fn a_comment_that_is_no_condition_stays_one() {
    assert_formats(
        "a.html",
        "<!--[ift]><![endif]-->\n",
        "<!--[ift]><![endif]-->\n",
    );
    assert_formats(
        "a.html",
        "<!--[if(IE)]><p>x</p><![endif]-->\n",
        "<!--[if (IE)]><p>x</p><![endif]-->\n",
    );
}

#[test]
fn the_space_around_a_comment_in_astro_text_stays() {
    assert_formats(
        "a.astro",
        "Increment for the next instance and more.\nlocals[currentGroupIndexSymbol] <!-- a -->=\n",
        "Increment for the next instance and more. locals[currentGroupIndexSymbol]{\" \"}\n<!-- a -->=\n",
    );
    assert_formats("a.astro", "x\n<!-- c -->y\n", "x\n<!-- c -->y\n");
}

#[test]
fn a_page_of_wide_spaces_is_not_emptied() {
    assert_formats("a.html", "\u{3000}\n", "\u{3000}\n");
}

#[test]
fn a_condition_around_an_unfinished_tag_gets_no_new_lines() {
    assert_formats(
        "a.html",
        "a<!--[if IE]><p<![endif]-->b\n",
        "a<!--[if IE]><p<![endif]-->b\n",
    );
}

#[test]
fn words_around_a_comment_and_a_style_stay_apart() {
    assert_formats(
        "a.svelte",
        "o<!-- c -->\n<style></style>p\n",
        "o p\n\n<!-- c -->\n<style></style>\n",
    );
}

#[test]
fn an_astro_end_tag_keeps_its_comment() {
    assert_formats("a.astro", "<p>a</* c *//p>\n", "<p>a</* c *//p>\n");
    assert_formats("a.astro", "<p>a</* c */ /p>\n", "<p>a</* c */ /p>\n");
    assert_formats("a.astro", "<p>a</p\n>\n", "<p>a</p>\n");
}

#[test]
fn an_astro_line_break_next_to_a_comment_stays_a_line_break() {
    assert_formats(
        "a.astro",
        "{sold && (\n  <p>\n    Sold out<!-- TODO -->\n    since yesterday\n  </p>\n)}\n",
        "{sold && (\n  <p>\n    Sold out<!-- TODO -->\n    since yesterday\n  </p>\n)}\n",
    );
    assert_formats(
        "a.astro",
        "<p>\n  {i.name},<!-- name -->\n    born\n</p>\n",
        "<p>\n  {i.name},<!-- name -->\n  born\n</p>\n",
    );
    assert_formats(
        "a.astro",
        "<p>b\n<!-- c -->e</p>\n",
        "<p>\n  b\n  <!-- c -->e\n</p>\n",
    );
    assert_formats(
        "a.astro",
        "<p>b\r\n<!-- c -->\r\ne</p>\r\n",
        "<p>\n  b\n  <!-- c -->\n  e\n</p>\n",
    );
    assert_formats(
        "a.astro",
        "<p>x<!-- c --> y</p>\n",
        "<p>x<!-- c --> y</p>\n",
    );
}

#[test]
fn an_astro_line_break_before_a_bracket_in_text_stays_a_line_break() {
    assert_formats("a.astro", "<p>a\n<= c</p>\n", "<p>\n  a\n  <= c\n</p>\n");
    let words = "aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb cccccccccccccc";
    assert_formats(
        "a.astro",
        &format!("<p>{words} dddd <= e</p>\n"),
        &format!("<p>\n  {words}\n  dddd <= e\n</p>\n"),
    );
}

#[test]
fn an_astro_attribute_with_an_equals_sign_and_no_value_stays_so() {
    assert_formats("a.astro", "<meta t=>\n", "<meta t=>\n");
}

#[test]
fn an_astro_start_tag_keeps_the_comment_before_its_name() {
    assert_formats("a.astro", "</* c */p>a</p>\n", "</* c */p>a</p>\n");
}

#[test]
fn a_line_that_breaks_behind_an_astro_comment_keeps_the_space() {
    let words = "aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    assert_formats(
        "a.astro",
        &format!("<p>{words} Row<!-- comment --> more text</p>\n"),
        &format!("<p>\n  {words} Row<!-- comment -->{{\" \"}}\n  more text\n</p>\n"),
    );
    assert_formats(
        "a.astro",
        &format!("<p>{words} Row <!-- comment --> more text</p>\n"),
        &format!("<p>\n  {words} Row <!-- comment -->{{\" \"}}\n  more text\n</p>\n"),
    );
}

#[test]
fn a_script_in_a_vue_svg_with_markup_in_it_keeps_its_lines() {
    assert_formats(
        "a.vue",
        "<template><svg><script>\n  // one\n  a()\n  <b></b>\n    // two\n  b()\n</script></svg></template>\n",
        "<template>\n  <svg>\n    <script>\n      // one\n      a()\n      <b></b>\n        // two\n      b()\n    </script>\n  </svg>\n</template>\n",
    );
}

#[test]
fn nothing_joins_the_line_of_a_comment_in_an_astro_tag() {
    assert_formats(
        "a.astro",
        "<C // x\n/>\n<C a // x\n b/>\n",
        "<C // x\n/>\n<C\n  a // x\n  b\n/>\n",
    );
    assert_formats(
        "a.astro",
        "<div><p a={1} // it's {x} <b>\n @click=\"e\" // y\n  // z\n>a</p></div>\n",
        "<div>\n  <p\n    a={1} // it's {x} <b>\n    @click=\"e\" // y\n    // z\n  >\n    a\n  </p>\n</div>\n",
    );
}

#[test]
fn a_comment_in_an_attribute_of_an_astro_component_stays_there() {
    assert_formats(
        "a.astro",
        "<C a={/* x */ 1}>c <b>d</b></C>\n",
        "<C a={/* x */ 1}>c <b>d</b></C>\n",
    );
    assert_formats(
        "a.astro",
        "<C a // x\n b>c <b>d</b></C>\n",
        "<C\n  a // x\n  b\n>c <b>d</b>\n</C>\n",
    );
}

#[test]
fn text_after_a_comment_in_a_vue_svg_style_does_not_move_right_each_time() {
    assert_formats(
        "a.vue",
        "<template><svg><style><!-- c -->a\n  b\n    c</style></svg></template>\n",
        "<template>\n  <svg>\n    <style>\n      <!-- c -->a\n      b\n        c\n    </style>\n  </svg>\n</template>\n",
    );
}

#[test]
fn markup_kept_as_written_in_astro_braces_gets_no_line_break_each_time() {
    assert_formats(
        "a.astro",
        "<p>{<!-- c --> <b>x</b> a\n}</p>\n",
        "<p>{<!-- c --> <b>x</b> a}</p>\n",
    );
}

#[test]
fn a_countdown_in_an_event_handler_is_no_comment() {
    assert_formats(
        "a.html",
        "<b onclick=\"for(var i=n;i-->0;){f(i)}\"></b>\n",
        "<b\n  onclick=\"\n    for (var i = n; i-- > 0;) {\n      f(i);\n    }\n  \"\n></b>\n",
    );
}

#[test]
fn text_behind_dashes_on_a_line_closes_no_front_matter_in_html() {
    assert_formats("a.html", "---e\n--->\n", "---e --->\n");
}

#[test]
fn a_condition_glued_to_text_gets_no_new_line_each_time() {
    assert_formats(
        "a.html",
        "<div>a<!--[if IE]><b><![endif]-->x</div>\n",
        "<div>\n  a<!--[if IE]><b><![endif]-->x\n</div>\n",
    );
}

#[test]
fn a_comment_on_the_last_line_of_a_vue_value_stays_in_its_quotes() {
    assert_formats(
        "a.vue",
        "<template><p v-for=\"(c, i) in d\n/* k */\" #a=\"{ b }\n/* k */\" :c=\"{ d }\n/* k */\">a</p></template>\n",
        "<template>\n  <p\n    v-for=\"(c, i) in\n      d\n      /* k */\n    \"\n    #a=\"\n      { b }\n      /* k */\n    \"\n    :c=\"\n      { d }\n      /* k */\n    \"\n  >\n    a\n  </p>\n</template>\n",
    );
    assert_formats(
        "a.vue",
        "<template><p v-for=\"c in d /* k */\">a</p></template>\n",
        "<template><p v-for=\"c in d /* k */\">a</p></template>\n",
    );
}

#[test]
fn a_block_that_closes_itself_takes_in_nothing_behind_it() {
    assert_formats(
        "a.vue",
        "<i18n src=\"a\"/><html><b>a</b></html>\n",
        "<i18n src=\"a\" />\n<html>\n  <b>a</b>\n</html>\n",
    );
}

#[test]
fn an_html_element_that_ends_an_svg_keeps_its_spaces() {
    assert_formats(
        "a.html",
        "<div><svg><pre>  a  b </pre></svg></div>\n",
        "<div>\n  <svg><pre>  a  b </pre></svg>\n</div>\n",
    );
    assert_formats(
        "a.html",
        "<div>x<svg><b> a </b></svg></div>\n",
        "<div>\n  x<svg><b> a </b></svg>\n</div>\n",
    );
}

#[test]
fn a_wide_space_in_front_of_a_svelte_script_is_not_lost() {
    assert_formats(
        "a.svelte",
        "x\u{a0}<script></script>\n",
        "<script></script>\n\nx&nbsp;\n",
    );
    assert_formats(
        "a.svelte",
        "\u{2028}<script></script>\n",
        "<script></script>\n\n&#8232;\n",
    );
}

#[test]
fn a_condition_at_the_end_of_an_element_gets_no_new_line() {
    assert_formats(
        "a.html",
        "<v>a<!--[if IE]><b><![endif]--></v>\n",
        "<v\n  >a<!--[if IE]><b><![endif]--></v>\n",
    );
}

#[test]
fn the_line_break_before_the_last_text_of_an_astro_page_stays() {
    assert_formats("a.astro", "<b>x</b>\n.\n", "<b>x</b>\n.\n");
    assert_formats(
        "a.astro",
        "<b>x</b>\n.\n<style></style>\n",
        "<b>x</b>\n.\n<style></style>\n",
    );
    assert_formats("a.astro", "<b>x</b>\n.<i>y</i>\n", "<b>x</b>\n.<i>y</i>\n");
}

#[test]
fn no_line_break_is_added_before_the_last_text_of_an_astro_page() {
    assert_formats(
        "a.astro",
        "<b><i></i></b>abc\n",
        "<b>\n  <i></i>\n</b>abc\n",
    );
    let word = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    for gap in ["", " ", "\n"] {
        let page = format!("<b>{word}</b>{gap}{word}\n");
        assert_formats("a.astro", &page, &page);
    }
}

#[test]
fn a_byte_order_mark_behind_a_svelte_style_stays_text() {
    assert_formats(
        "a.svelte",
        "<style></style>\u{feff}<b>x</b>\n",
        "&#65279;<b>x</b>\n\n<style></style>\n",
    );
}

#[test]
fn tags_that_never_end_are_refused() {
    for (name, text) in [
        ("a.vue", "<script </c</script>\n"),
        ("a.html", "<div>}<//->d\n"),
        ("a.astro", "a <//\nbr>b\n"),
        ("a.astro", "</ // c\nbr>b\n"),
        ("a.html", "<pre><code></code><//e>>\n"),
        ("a.html", "<script></script</script>\n"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", name])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{text}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn everything_behind_the_element_that_ends_an_svg_keeps_its_spaces() {
    assert_formats(
        "a.astro",
        "<svg><b>x <a>y</a> z</b></svg>\n",
        "<svg>\n  <b>\n    x <a>y</a> z\n  </b>\n</svg>\n",
    );
    assert_formats(
        "a.html",
        "<svg><g></g><b>a</b> <a>c</a></svg>\n",
        "<svg>\n  <g></g>\n  <b>a</b> <a>c</a>\n</svg>\n",
    );
}

#[test]
fn empty_lines_before_the_last_text_of_an_astro_page_go() {
    assert_formats(
        "a.astro",
        "<p>x</p>\n\nLast words here.\n",
        "<p>x</p>\nLast words here.\n",
    );
}

#[test]
fn a_line_break_beside_a_single_character_stays_in_astro() {
    for page in [
        "<a href=\"/\">Home</a>\n|\n<a href=\"/b\">About</a>\n",
        "<b>You</b>\nI <i>e</i>\n",
        "<nav>\n  <a>x</a>\n  |\n  <a>y</a>\n</nav>\n",
        "<p>\n  <b>x</b>\n  , <i>y</i>\n</p>\n",
        "<p>\n  <b>x</b>,<i>y</i>\n</p>\n",
    ] {
        assert_formats("a.astro", page, page);
    }
}

#[test]
fn a_page_with_only_a_byte_order_mark_keeps_it() {
    for name in ["a.html", "a.vue", "a.astro", "a.svelte"] {
        assert_formats(name, "\u{feff}", "\u{feff}");
    }
}

#[test]
fn markup_in_parentheses_keeps_them_before_other_code_in_astro() {
    let pages = [
        "{(<b>x</b>) || a}\n",
        "{(<b>x</b>) ? a : b}\n",
        "{(<b>x</b>) + a}\n",
        "{(<b>x</b> /* c */)}\n",
        "{(<b>x</b>) /* c */}\n",
        "{\n  (<b>x</b>) // c\n}\n",
    ];
    for page in pages {
        assert_formats("a.astro", page, page);
    }
    assert_formats("a.astro", "{(<b>x</b>)}\n", "{<b>x</b>}\n");
    assert_formats(
        "a.astro",
        "<A a={(<b>x</b>) || a} />\n",
        "<A a={<b>x</b> || a} />\n",
    );
    for version in ["^6.0.0", "^7.0.0"] {
        let dir = tempfile::tempdir().unwrap();
        let package = format!("{{ \"dependencies\": {{ \"astro\": \"{version}\" }} }}\n");
        std::fs::write(dir.path().join("package.json"), package).unwrap();
        let path = dir.path().join("a.astro");
        std::fs::write(&path, pages[0]).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "a.astro"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{version}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            pages[0],
            "{version}"
        );
    }
}

#[test]
fn a_written_space_in_the_last_text_of_an_astro_page_stays_as_it_is() {
    for page in [
        "<b>x</b>\ny{\" \"}z\n",
        "<b>x</b>\ny{\" \"}\nz\n",
        "{a}\n>{\" \"}-\n",
    ] {
        assert_formats("a.astro", page, page);
    }
    assert_formats("a.astro", "a{\" \"}\nb\n", "a b\n");
    assert_formats("a.astro", "<b>x</b>{\" \"}\nb\n", "<b>x</b> b\n");
}

#[test]
fn a_space_beside_a_comment_at_the_edge_of_an_astro_component_is_kept() {
    assert_formats(
        "a.astro",
        "<my-el> <!-- c -->a</my-el>\n",
        "<my-el>\n  {\" \"}\n  <!-- c -->a</my-el>\n",
    );
    assert_formats(
        "a.astro",
        "<my-el>a<!-- c --> </my-el>\n",
        "<my-el>a<!-- c -->{\" \"}</my-el>\n",
    );
}

#[test]
fn an_ignored_element_keeps_the_end_of_a_conditional_comment() {
    let page = "<!--prettier-ignore-->\n<div><!--[if X]><!--><p><!--<![endif]-->\n";
    assert_formats("a.html", page, page);
}

#[test]
fn a_pattern_at_the_start_of_a_svelte_expression_keeps_its_parentheses() {
    let page = "{(/a/.test(name))}\n<p>{(/a/)}</p>\n";
    assert_formats("a.svelte", page, page);
    assert_formats("a.svelte", "{(a   )}\n", "{a}\n");
}

#[test]
fn a_comment_in_a_svelte_tag_that_starts_with_a_slash_is_one_comment() {
    let page = "<p /*/ a */ b></p>\n";
    assert_formats("a.svelte", page, page);
}

#[test]
fn front_matter_with_markup_is_formatted_in_astro() {
    assert_formats(
        "a.astro",
        "---\nconst   a = <p   >hi</p>;\n---\n\n<div  >{a}</div>\n",
        "---\nconst a = <p>hi</p>;\n---\n\n<div>{a}</div>\n",
    );
}

#[test]
fn front_matter_with_a_line_that_starts_with_dashes_stays_as_written() {
    assert_formats(
        "a.html",
        "---\na:   1\n--- note\nb: 2\n---\n<p  >a</p>\n",
        "---\na:   1\n--- note\nb: 2\n---\n\n<p>a</p>\n",
    );
}

#[test]
fn an_open_pre_at_the_end_of_an_html_template_stays_as_written() {
    let code = "/* HTML */ `<pre> `;\n";
    assert_formats("a.js", code, code);
}

#[test]
fn a_comment_before_the_last_comma_of_slot_props_stays_in_the_quotes() {
    let page = "<template>\n  <p #a=\"{ c }\n  /* x */,\"></p>\n</template>\n";
    let expected =
        "<template>\n  <p\n    #a=\"\n      { c }\n      /* x */\n    \"\n  ></p>\n</template>\n";
    assert_formats("a.vue", page, expected);
}

#[test]
fn dashes_in_the_code_of_astro_front_matter_do_not_end_it() {
    for code in [
        "// <Header>--- top of page",
        "const arrow = \"->---\";",
        "/* <b>--- */",
        "const line = `<p>---`;",
        "const line = /<p>---/;",
    ] {
        assert_formats(
            "a.astro",
            &format!("---\n{code}\nconst a   = 1;\n---\n<p   >x</p>\n"),
            &format!("---\n{code}\nconst a = 1;\n---\n\n<p>x</p>\n"),
        );
    }
}

#[test]
fn brackets_in_the_strings_and_comments_of_astro_code_open_no_tag() {
    for code in [
        "\"1 > < 2 < 3\"",
        "\"a></* b\"",
        "title /* \"> < b <\" */",
        "x ? \"<{' '}b\" : \"\"",
        "`<div></div>\n< /div>\n<p>`",
        "`> <${a}{ < /* b`",
        "/> <\\/a</.test(a)",
        "a < b",
        "a /* c */ < b",
        "a < /* c */ b",
        "a && \"a < > < }\"",
    ] {
        assert_formats(
            "a.astro",
            &format!("<p   >{{{code}}}</p>\n"),
            &format!("<p>{{{code}}}</p>\n"),
        );
    }
}

fn refused(name: &str, page: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(page.as_bytes()).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn a_loose_bracket_in_astro_markup_is_named_where_it_stands() {
    let printed = refused("a.astro", "<p>x</p>\n{<!---->\n  <{\" \"}>}\n");
    assert!(
        printed.contains("a `<` that opens no tag at 3:3"),
        "{printed}"
    );
}

#[test]
fn a_pattern_in_a_svelte_list_gets_one_pair_of_parentheses() {
    let page = "{(/a/.exec(b), 1)}\n";
    assert_formats("a.svelte", page, page);
    assert_formats("a.svelte", "{((/a/.exec(b))   , 1)}\n", page);
}

#[test]
fn a_comment_with_brackets_before_astro_markup_opens_no_tag() {
    let page = "{a.map((b) => (\n  /* foo < > < } */ <div id={b}>c</div>\n))}\n";
    assert_formats("a.astro", page, page);
    assert_formats(
        "a.astro",
        "{a.map(b => (\n  /* foo < > < } */ <div id={b}>c</div>\n))}\n",
        page,
    );
}

#[test]
fn an_awaited_svelte_expression_with_markup_in_a_string_is_formatted() {
    for (source, expected) in [
        (
            "<p>{await a( '<b></b>' )}</p>\n",
            "<p>{await a(\"<b></b>\")}</p>\n",
        ),
        (
            "{@html await a( '<b></b>' )}\n",
            "{@html await a(\"<b></b>\")}\n",
        ),
        (
            "{#each await a( '<b></b>' ) as b}{b}{/each}\n",
            "{#each await a(\"<b></b>\") as b}{b}{/each}\n",
        ),
        (
            "{#if a}\n  {@const b = await a( '<b></b>' )}\n  {b}\n{/if}\n",
            "{#if a}\n  {@const b = await a(\"<b></b>\")}\n  {b}\n{/if}\n",
        ),
    ] {
        assert_formats("a.svelte", source, expected);
    }
}

#[test]
fn a_bracket_in_a_text_inside_astro_markup_is_a_text() {
    for page in [
        "<div>{list.map((a) => <li><b>{a.x}</b> < 5</li>)}</div>\n",
        "<div>{ok && <p><br/> < 3 <br/></p>}</div>\n",
        "<div>{ok && <p>a < {\" \"}b</p>}</div>\n",
        "<p>{cond && <><b>x</b> < y</>}</p>\n",
        "<p>{list.map((x) => <li>{x} > < y</li>)}</p>\n",
    ] {
        let output = format("a.astro", &page.replacen('>', "   >", 1));
        assert!(output.contains(" < "), "{output}");
        let words = |text: &str| {
            text.replace("{\" \"}", "")
                .replace([' ', '\n', '(', ')'], "")
        };
        assert_eq!(words(&output), words(page));
        assert_formats("a.astro", &output, &output);
    }
}

#[test]
fn a_closed_iframe_before_an_iframe_in_an_attribute_is_formatted() {
    assert_formats(
        "a.astro",
        "<iframe src=\"x\" />\n<Code   code=\"<iframe></iframe>\" />\n",
        "<iframe src=\"x\" />\n<Code code=\"<iframe></iframe>\" />\n",
    );
    assert_formats(
        "a.vue",
        "<template>\n  <iframe src=\"x\" />\n  <input   value=\"<iframe src='x'></iframe>\" />\n</template>\n",
        "<template>\n  <iframe src=\"x\" />\n  <input value=\"<iframe src='x'></iframe>\" />\n</template>\n",
    );
}

#[test]
fn a_page_is_refused_only_when_its_tags_or_texts_would_change() {
    for (name, page, message) in [
        (
            "a.astro",
            "{\n  <!-- note -->\n  <{\" \"}y\n}\n",
            "a `<` that opens no tag at 3:3",
        ),
        (
            "a.astro",
            "</* a   b */meta>\n",
            "a `<` that opens no tag at 1:1",
        ),
        (
            "a.astro",
            "note{\" \"}---\n<p>---</p>\n",
            "front matter that does not end at 1:10",
        ),
        (
            "a.html",
            "<iframe><p id=a title=\"</iframe>\"></p></iframe>\n",
            "an end tag in the text of an iframe at 1:9",
        ),
    ] {
        let printed = refused(name, page);
        assert!(printed.contains(message), "{printed}");
    }
    assert_formats(
        "a.astro",
        "{<b>x</b></* note */i>y</i>}\n",
        "{\n  <b>x</b>\n  </* note */i>y</i>\n}\n",
    );
    assert_formats("a.astro", "</* note */meta>\n", "</* note */meta>\n");
    assert_formats(
        "a.html",
        "<iframe><p   title=\"</iframe>\"></p></iframe>\n",
        "<iframe><p title=\"</iframe>\"></p></iframe>\n",
    );
}
