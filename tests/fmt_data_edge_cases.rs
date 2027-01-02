#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn run(name: &str, source: &str) -> (bool, String) {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(name);
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .arg(Path::new(name))
        .current_dir(project.path())
        .output()
        .unwrap();
    (
        output.status.success(),
        std::fs::read_to_string(&path).unwrap(),
    )
}

fn becomes(name: &str, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        for text in [source, expected] {
            let (passed, formatted) = run(name, text);
            assert!(passed, "{text:?} was refused");
            assert_eq!(formatted, *expected, "{text:?}");
        }
    }
}

fn refuses(name: &str, sources: &[&str]) {
    for source in sources {
        assert_eq!(run(name, source), (false, (*source).to_owned()));
    }
}

#[test]
fn a_yaml_scalar_of_unusual_spaces_stays() {
    becomes(
        "a.yaml",
        &[
            ("\u{3000}", "\u{3000}\n"),
            ("\u{2028}\n", "\u{2028}\n"),
            ("\u{85}\n", "\u{85}\n"),
            ("\u{a0}\n", "\u{a0}\n"),
            (" \u{feff}a", "--- \u{feff}a\n"),
            ("---\n\u{feff}a", "---\n\u{feff}a\n"),
        ],
    );
}

#[test]
fn a_comment_after_an_empty_yaml_pair_stays_inside_the_brackets() {
    becomes(
        "a.yaml",
        &[
            ("[: #\n]\n", "[\n  : , #\n]\n"),
            ("{: #\n}\n", "{\n  : , #\n}\n"),
            ("{ : # c\n , a: b}\n", "{\n  : , # c\n  a: b,\n}\n"),
            ("{a, : }\n", "{ a, : }\n"),
        ],
    );
}

#[test]
fn a_flow_scalar_may_end_in_a_hyphen() {
    becomes(
        "a.yaml",
        &[
            ("{1 - ,3}\n", "{ 1 -, 3 }\n"),
            ("[l - ]\n", "[l -]\n"),
            ("[-- -\n]\n", "[-- -]\n"),
        ],
    );
    becomes(
        "a.yaml",
        &[
            ("[y:: ]\n", "[y:: ]\n"),
            ("{-: }\n", "{ -: }\n"),
            ("{y:: }\n", "{ y:: }\n"),
            ("{y:: , a: 1}\n", "{ y:: , a: 1 }\n"),
        ],
    );
    refuses("a.yaml", &[": 1\n\t#\n k\n"]);
    refuses("a.yaml", &["[-]\n", "{a: -}\n", "[ -, b]\n"]);
}

#[test]
fn spaces_after_a_kept_block_header_add_no_line() {
    becomes(
        "a.yaml",
        &[
            (">+\n ", ">+\n "),
            ("a: |+\n  ", "a: |+\n  "),
            ("a: |+\n\n  ", "a: |+\n\n"),
        ],
    );
}

#[test]
fn a_tagged_text_like_a_document_marker_stays_a_text() {
    becomes(
        "a.yaml",
        &[
            ("!a # c\n ---\n", "!a # c\n ---\n"),
            ("&a # c\n --- b\n", "&a # c\n --- b\n"),
            ("&a # c\n    ...\n", "&a # c\n ...\n"),
            ("&a # c\n b\n", "&a # c\nb\n"),
        ],
    );
}

#[test]
fn an_empty_yaml_key_after_an_open_key_keeps_its_question_mark() {
    becomes(
        "a.yaml",
        &[
            ("? a # c\n?\n", "? a # c\n?\n"),
            ("? a # c\n?\n: 1\n", "? a # c\n?\n: 1\n"),
            ("? - a\n?\n", "? - a\n?\n"),
            ("? a # c\n? # d\n", "? a # c\n? # d\n"),
            ("# prettier-ignore\n? a\n?\n", "# prettier-ignore\n? a\n?\n"),
            ("x:\n  ? c # d\n? \n", "x:\n  ? c # d\n?\n"),
        ],
    );
}

#[test]
fn an_unclosed_toml_header_is_an_error() {
    refuses("a.toml", &["[[s]", "[[s]\n", "[s"]);
    becomes("a.toml", &[("[[ s ]]", "[[s]]\n")]);
}

#[test]
fn a_graphql_schema_without_operations_is_an_error() {
    refuses("a.graphql", &["schema", "schema {}\n", "schema @a\n"]);
    becomes("a.graphql", &[("extend schema @a", "extend schema @a\n")]);
}

#[test]
fn control_characters_in_a_graphql_string_stay_escaped() {
    becomes(
        "a.graphql",
        &[
            (
                "{a(b: \"\\b\\f\\n\\r\\u0000\\u001f\")}\n",
                "{\n  a(b: \"\\b\\f\\n\\r\\u0000\\u001F\")\n}\n",
            ),
            (
                "{a(b: \"\\t\\u00e9\\u2028\")}\n",
                "{\n  a(b: \"\t\u{e9}\u{2028}\")\n}\n",
            ),
        ],
    );
}

#[test]
fn prose_between_two_markdown_rules_stays_prose() {
    becomes(
        "a.md",
        &[
            ("---\n\nfoo\n\n---\n\nbar\n", "---\n\nfoo\n\n---\n\nbar\n"),
            ("---\n\n# a\n\n---\n", "---\n\n# a\n\n---\n"),
            ("---\n\n- a\n- b\n---\n", "---\n\n- a\n- b\n---\n"),
            ("---\n- a:   1\n---\n", "---\n- a: 1\n---\n"),
            (
                "---\n\ntitle:   x\n\n---\n\nbar\n",
                "---\ntitle: x\n---\n\nbar\n",
            ),
        ],
    );
}

#[test]
fn brackets_with_two_spaces_do_not_become_a_task() {
    becomes(
        "a.md",
        &[
            ("- [  ] a\n", "- [  ] a\n"),
            ("* [   ]   a   b\n* [x] c\n", "- [   ] a b\n- [x] c\n"),
        ],
    );
}

#[test]
fn a_lazy_line_that_looks_like_a_list_stays_text() {
    becomes(
        "a.md",
        &[
            ("  2. t\n<a>\n    - x\n", "2. t\n   <a> - x\n"),
            ("[^a]: <!--\n\n    x\n", "[^a]:\n    <!--\n    \n    x\n"),
        ],
    );
}

#[cfg(feature = "python")]
#[test]
fn a_python_block_of_comments_that_is_off_keeps_its_blank_lines() {
    becomes(
        "a.py",
        &[
            (
                "n\n# fmt: off\n\n# fmt: on\n",
                "n\n# fmt: off\n\n# fmt: on\n",
            ),
            (
                "if n:\n  n\n  # fmt: off\n  # c\n\n  # fmt: on\n",
                "if n:\n    n\n    # fmt: off\n    # c\n\n    # fmt: on\n",
            ),
        ],
    );
}

#[cfg(feature = "python")]
#[test]
fn a_python_backslash_above_an_empty_line_never_joins_statements() {
    refuses(
        "a.py",
        &["# fmt: off\ndef c():\n    ({})\\\n\n    ({\"\"})\n"],
    );
    becomes("a.py", &[("a\\\n\nb\n", "a\nb\n")]);
}

#[cfg(feature = "python")]
#[test]
fn a_python_loop_target_with_a_comment_never_loses_its_brackets() {
    refuses(
        "a.py",
        &[
            "for (  # c\n    ()\n) in x:\n    pass\n",
            "for (  # c\n    (a, b)\n) in x:\n    pass\n",
        ],
    );
    let kept = "for (  # c\n    a\n) in x:\n    pass\n";
    becomes("a.py", &[(kept, kept)]);
}

#[test]
fn nested_empty_lists_do_not_become_a_rule() {
    becomes(
        "a.md",
        &[
            ("- * *\n", "* - -\n"),
            ("1. - * *\n", "1. * - -\n"),
            ("- * + -  a\n", "- - - - a\n"),
        ],
    );
}

#[test]
fn a_joined_or_unindented_markdown_line_stays_text() {
    becomes(
        "a.md",
        &[
            ("**\n*\n", "\\** *\n"),
            ("\u{c}[^1]: a\n", "\\[^1]: a\n"),
            ("[r]:'\n    [^1]:\n", "[r]: '\n\n\\[^1]:\n"),
            ("a\n**\n*\n", "a\n\\** *\n"),
            ("*a\n    ---\nb*\n", "_a\n\\---\nb_\n"),
            ("{{a}}\n\n  {% b\n%}\n", "{{a}}\n\n  {% b\n%}\n"),
        ],
    );
}

#[test]
fn a_yaml_key_keeps_its_tag_and_its_kind() {
    becomes(
        "a.yaml",
        &[
            ("? !a # c\n b\n", "? !a # c\n  b\n"),
            ("- ? &a # c\n   b\n", "- ? &a # c\n    b\n"),
            ("!!set\n-:\n?:\nb:\n", "!!set\n-:\n?:\n? b\n"),
        ],
    );
}

#[test]
fn two_lists_in_a_markdown_item_keep_the_empty_line_between_them() {
    becomes(
        "a.md",
        &[
            ("* a\n  1. b\n\n  * c\n", "- a\n  1. b\n\n  - c\n"),
            ("- a\n\n  - b\n  1. c\n", "- a\n\n  - b\n  1. c\n"),
        ],
    );
}

#[test]
fn a_yaml_text_key_at_the_end_of_a_file_gets_no_line_break() {
    becomes(
        "a.yaml",
        &[("? |\n k", "? |\n  k"), ("? |\n k\n", "? |\n  k\n")],
    );
}

#[test]
fn text_below_a_list_that_ends_in_a_tag_stays_outside_the_list() {
    becomes(
        "a.md",
        &[(" - c\n{{ x }}\n\n  text\n", "- c\n{{ x }}\n\ntext\n")],
    );
}

#[test]
fn an_empty_schema_extension_and_a_lone_nan_key_are_errors() {
    refuses("a.graphql", &["extend schema @e {}\n"]);
    refuses("a.json5", &["{NaN, a: 1}\n"]);
}

#[cfg(feature = "python")]
#[test]
fn python_comments_that_would_disappear_are_errors() {
    refuses(
        "a.py",
        &[
            "def f[*  # c\n    Ts]():\n    pass\n",
            "class A[\n    T,\n    **  # c\n    P,\n]:\n    pass\n",
            "def f[*\n    # c\n    Ts]():\n    pass\n",
        ],
    );
    let kept = "f(\n    *  # c\n    a\n)\nx = \"!r\"  # c\n";
    assert!(run("a.py", kept).0);
}

#[test]
fn indented_markdown_code_below_an_ignore_comment_stays_code() {
    for source in [
        "<!-- prettier-ignore -->\n    a\n      b\n",
        "<!-- prettier-ignore -->\n      a\n    b\n",
    ] {
        becomes("a.md", &[(source, source)]);
    }
}

#[test]
fn markdown_list_items_keep_their_code_and_headings() {
    becomes(
        "a.md",
        &[
            ("-     a\n-\n\n    b\n", "-     a\n-\n\n    b\n"),
            ("-\n  --\n  -\n", "* --\n  -\n"),
        ],
    );
}

#[cfg(feature = "python")]
#[test]
fn a_python_backslash_inside_a_text_is_fine_when_formatting_is_off() {
    let source = "# fmt: off\nx = \"\"\"a\\\n\nb\"\"\"\n";
    becomes("a.py", &[(source, source)]);
}

#[cfg(feature = "python")]
#[test]
fn a_python_comment_beside_a_plain_conversion_is_formatted() {
    becomes(
        "a.py",
        &[
            (
                "f\"\"\"{x!r # c\n}\"\"\"\n",
                "f\"\"\"{\n    x!r  # c\n}\"\"\"\n",
            ),
            (
                "f\"\"\"{x # c\n!r}\"\"\"\n",
                "f\"\"\"{\n    x!r  # c\n}\"\"\"\n",
            ),
            (
                "x = f\"{a  # c\n.e!r}\"\n",
                "x = f\"{\n    a.e!r  # c\n}\"\n",
            ),
        ],
    );
    refuses(
        "a.py",
        &[
            "f\"\"\"{x=!r # c\n}\"\"\"\n",
            "f\"\"\"{x!r # c\n:>3}\"\"\"\n",
            "f\"\"\"{x # c\n!r:>3}\"\"\"\n",
        ],
    );
}

#[cfg(feature = "python")]
#[test]
fn python_comments_behind_await_never_break_the_statement() {
    refuses(
        "a.py",
        &["async def f():\n    t = (await  # c\n    (g()))\n"],
    );
    assert!(
        run(
            "a.py",
            "async def f():\n    # await\n    t = await g()  # c\n"
        )
        .0
    );
}

#[cfg(feature = "python")]
#[test]
fn python_context_managers_stay_as_many_as_they_are() {
    refuses(
        "a.py",
        &[
            "with ((a := b),): pass\n",
            "with c, d: pass\nwith ((a := (b, c)),): pass\n",
        ],
    );
    becomes(
        "a.py",
        &[
            ("with ((a := b)): pass\n", "with (a := b):\n    pass\n"),
            (
                "with ((a := b), c): pass\n",
                "with (a := b), c:\n    pass\n",
            ),
            (
                "with ((a, b)) as c: pass\n",
                "with (a, b) as c:\n    pass\n",
            ),
            ("with ((a, b)): pass\n", "with a, b:\n    pass\n"),
            ("with (((),)): pass\n", "with (\n    (),\n):\n    pass\n"),
            (
                "with (((a, b), (c, d))): pass\n",
                "with (a, b), (c, d):\n    pass\n",
            ),
        ],
    );
}

#[test]
fn a_template_tag_in_a_markdown_list_never_swallows_the_next_item() {
    becomes(
        "a.md",
        &[
            (
                "1. a\n{% x %}\nb\n2. c\n3. d\n",
                "1. a\n{% x %}\nb\n2. c\n3. d\n",
            ),
            ("- a\n{{ x }}\nb\n- c\n", "- a\n{{ x }}\nb\n- c\n"),
            ("{% x %}\n    a\nb\n", "{% x %}\n    a\nb\n"),
            ("{{ a  \nb }}\n", "{{ a  \nb }}\n"),
        ],
    );
}

#[test]
fn markdown_text_below_a_quote_or_a_false_tag_stays_where_it_was() {
    becomes(
        "a.md",
        &[
            ("- > t\n  >\n  u\n", "- > t\n  >\n  u\n"),
            ("- a\n- > b\n\n  - c\n", "- a\n- > b\n\n  - c\n"),
            ("- <1>\nc\n", "- <1>\n  c\n"),
            ("-\n   <!--\n  k -->\n", "- <!--\n  k -->\n"),
            ("- <br>\nb\n", "- <br>\nb\n"),
            ("   -     a\n    0\n", "   -     a\n    0\n"),
        ],
    );
}

#[test]
fn markdown_emphasis_that_readers_pair_differently_stays_as_written() {
    becomes(
        "a.md",
        &[
            ("**t*>*>\n", "**t*>*>\n"),
            ("[r]: x\n2. b **t*>*>\n", "[r]: x\n\n2\\. b **t*>*>\n"),
            (":*{*6**\n", ":*{*6**\n"),
            ("***a** b*\n", "_**a** b_\n"),
            ("***a* b**\n", "**_a_ b**\n"),
        ],
    );
}

#[test]
fn markdown_text_never_becomes_a_link_a_note_or_front_matter() {
    becomes(
        "a.md",
        &[
            ("[a]([b](c\\))\n", "[a]([b](c\\))\n"),
            ("[r]: x\n    [^1]: y\n", "[r]: x\n    [^1]: y\n"),
            ("+++\n +++\nc\n", "\\+++\n+++\nc\n"),
            ("[^]:a\n", "[^]: a\n"),
        ],
    );
}

#[test]
fn markdown_lines_that_are_no_table_row_stay_text() {
    becomes(
        "a.md",
        &[
            ("g||\n-|-\n|\nd\n", "| g   |     |\n| --- | --- |\n|\nd\n"),
            ("a\t  \nb\n", "a\t  \nb\n"),
            ("+ --\n-\n  --\n", "- \\--\n\n* --\n"),
        ],
    );
}

#[test]
fn a_markdown_rule_below_a_template_tag_is_no_underline() {
    becomes(
        "a.md",
        &[
            ("{% endif %}\n***\n", "{% endif %}\n***\n"),
            ("{% endif %}\n\n***\n", "{% endif %}\n\n---\n"),
            (
                "{% include a.html %}\n- - -\ntext\n",
                "{% include a.html %}\n***\n\ntext\n",
            ),
            ("{% endif %}\n---\n", "{% endif %}\n---\n"),
            ("*)\n**\n*\n", "*)\n\\*\\* *\n"),
            ("- [  ]\u{c}b\n", "- [  ]\u{c}b\n"),
            ("[o]: d\n    <td>\n", "[o]: d\n    <td>\n"),
        ],
    );
}

#[test]
fn an_ignored_yaml_text_keeps_its_empty_lines() {
    let kept = |text: &'static str| (text, text);
    becomes(
        "a.yaml",
        &[
            kept("# prettier-ignore\nb: |+\n  t\n\n\n"),
            kept("# prettier-ignore\nb: |+\n  t\n\n\nc: 1\n"),
            kept("- # prettier-ignore\n  b: |+\n    t\n\n"),
            kept("# prettier-ignore\nb: |\n  t\n     \n"),
            (
                "# prettier-ignore\nb: |\n  t\n\n\n",
                "# prettier-ignore\nb: |\n  t\n",
            ),
        ],
    );
}

#[test]
fn an_ignored_yaml_part_moves_with_its_parent() {
    becomes(
        "a.yaml",
        &[
            (
                "steps:\n- name: a\n  # prettier-ignore\n  with:\n  - x\n  - y\n",
                "steps:\n  - name: a\n    # prettier-ignore\n    with:\n    - x\n    - y\n",
            ),
            (
                "a:\n    # prettier-ignore\n    b: |2\n          x\n",
                "a:\n  # prettier-ignore\n  b: |2\n        x\n",
            ),
            (
                "a:\n    # prettier-ignore\n    b: |+\n        x  \n          \n\n\n    c: 1\n",
                "a:\n  # prettier-ignore\n  b: |+\n      x  \n        \n\n\n  c: 1\n",
            ),
            (
                "a:\n    # oxfmt-ignore\n    b: [x,\n      y,\n        z\n    ]\n",
                "a:\n  # oxfmt-ignore\n  b: [x,\n    y,\n      z\n  ]\n",
            ),
            (
                "a:\n    # prettier-ignore\n    b: &x\n        # c\n        d:   1\n  # e\n        e: *x\n",
                "a:\n  # prettier-ignore\n  b: &x\n      # c\n      d:   1\n  # e\n      e: *x\n",
            ),
            (
                "a:\r\n    # prettier-ignore\r\n    b:\r\n    -   - 1\r\n        -   2\r\n",
                "a:\n  # prettier-ignore\n  b:\n  -   - 1\n      -   2\n",
            ),
            ("a: {{ x\n  y }}\n", "a: {{ x\n  y }}\n"),
        ],
    );
}

#[test]
fn a_yaml_flow_key_over_lines_keeps_its_question_mark() {
    becomes(
        "a.yaml",
        &[("? [o: a\nA]\n: 0\n", "? [o: a\n      A]\n: 0\n")],
    );
}

#[test]
fn an_ignored_list_in_a_markdown_quote_gets_one_empty_line() {
    becomes(
        "a.md",
        &[(
            "> <!-- prettier-ignore -->\n> - ```\n>\n> l\n",
            "> <!-- prettier-ignore -->\n> - ```\n>\n> l\n",
        )],
    );
}

#[test]
fn markdown_beside_tags_quotes_and_marks_reads_the_same_on_github() {
    becomes(
        "a.md",
        &[
            ("[r\n]: x\n    [^1]: y\n", "[r ]: x\n    [^1]: y\n"),
            ("+++'\n+++\nb\n", "+++'\n+++\nb\n"),
            ("> <e\n\t>\n", "> <e\n>     >\n"),
            ("{{ a }}\n[l]: b\nc\n", "{{ a }}\n[l]: b\nc\n"),
            ("*~***-*\n", "*~***-*\n"),
            ("a *d*\u{feff} b\n", "a *d*\u{feff} b\n"),
            ("> <0>\n    a\n", "> <0>\n> a\n"),
            (
                "> e||\n> -|-\n> |\n1\n-\n",
                "> | e   |     |\n> | --- | --- |\n> |\n1\n-\n",
            ),
            ("[](-[](\\))\n", "[](-[](\\))\n"),
            ("[a](b \"&amp;quot;\")\n", "[a](b \"&amp;quot;\")\n"),
        ],
    );
}

#[test]
fn markdown_that_only_looks_like_a_block_keeps_its_meaning() {
    becomes(
        "a.md",
        &[
            ("[r]: x\n*\n**\n\n- x\n", "[r]: x\n\n\\*\n**\n\n- x\n"),
            ("[]([]( ))\n", "[]([]( ))\n"),
            ("[](c \"[](c (\\)))\n", "[](c \"[](c (\\)))\n"),
            ("[](a \"\n    >\")\n", "[](a \"\n    >\")\n"),
            ("[a]: b \"x\n    # y\"\n", "[a]: b \"x\n    # y\"\n"),
            ("><0>\n    -\n", "> <0>\n> \\-\n"),
            ("><0>\n<0>\n", "> <0>\n> <0>\n"),
            ("<0>\n- a\n\n  -\n", "<0>\n\n- a\n\n  -\n"),
            ("---\n:\n--- 3\n---\n", "---\n:\n--- 3\n---\n"),
            ("- t\n  >>\n      >\n", "- t\n  > >\n      >\n"),
            ("- >>\n  >\n  u\n", "- > >\n  u\n"),
            (
                "g||\n-|-\n|\n    >\n",
                "| g   |     |\n| --- | --- |\n|\n    >\n",
            ),
            (
                "[Image ``b``]:g\n[Image ``b``][\n",
                "[Image ``b``]: g\n\n[Image ``b``][\n",
            ),
            ("{% a %}\n-\n  b\n", "{% a %}\n-\n  b\n"),
            (">i<!--\n\t<!-->\n", "> i<!--\n>     <!-->\n"),
            (
                "-\n  <!--prettier-ignore-->\n\n  i\n",
                "- <!--prettier-ignore-->\n\n  i\n",
            ),
            ("><!--\n>\n\n>\n", "> <!--\n\n>\n"),
            ("a\u{b}_1_ b\n", "a\u{b}_1_ b\n"),
        ],
    );
}

#[test]
fn a_task_box_on_a_line_of_its_own_does_not_move() {
    becomes(
        "a.md",
        &[
            ("-\n  [ ] a\n", "-\n  [ ] a\n"),
            ("-\n  [x]\n  a\n", "-\n  [x]\n  a\n"),
            ("-\n  [ ]\n", "- [ ]\n"),
            ("- [x]\n  a\n", "- [x]\n  a\n"),
            ("- [x] a\n", "- [x] a\n"),
        ],
    );
}

#[test]
fn a_comment_below_a_yaml_text_that_ends_in_an_empty_line_keeps_the_end_marker() {
    becomes(
        "a.yaml",
        &[
            ("a: |+\n  ab\n\n# c\n...\n", "a: |+\n  ab\n\n# c\n...\n"),
            ("a: |+\n  ab\n\n", "a: |+\n  ab\n\n"),
        ],
    );
}

#[test]
fn markdown_below_open_blocks_tags_and_ignore_comments_stays_in_its_block() {
    becomes(
        "a.md",
        &[
            ("- <0>\n  - a\n\n    -\n", "- <0>\n  - a\n\n    -\n"),
            ("<e\n\u{c}>\n", "<e\n\u{c}>\n"),
            ("><0>\n    >\n", "> <0> >\n"),
            ("[See  \nA]\n\n[See A]: x\n", "[See  \nA]\n\n[See A]: x\n"),
            (" - c\n{{}}\n\n  <!--\n", "- c\n{{}}\n\n <!--\n"),
            (
                "<!--prettier-ignore-->\n[^h]:\n",
                "<!--prettier-ignore-->\n[^h]:\n",
            ),
            (
                "><!--prettier-ignore-->\n>```\n>>\n",
                "> <!--prettier-ignore-->\n> ```\n>>\n",
            ),
            (
                "<!--prettier-ignore-->\n -\n      i\n",
                "<!--prettier-ignore-->\n -\n      i\n",
            ),
            ("* *\n\n       <\n", "- -\n\n       <\n"),
            ("*a***b*c***\n", "*a***b*c***\n"),
            ("[l]:[\n<b>\n-\n", "[l]: [\n    <b>\n-\n"),
            (" \u{feff}-\n- d\n", " \u{feff}-\n\n- d\n"),
            ("{{}}\n[l]:[\n\n[k]:i\n", "{{}}\n[l]:[\n\n[k]: i\n"),
            (
                "- g\n  <!--prettier-ignore-->\n\n  i\n",
                "- g\n  <!--prettier-ignore-->\n\n  i\n",
            ),
        ],
    );
}

#[test]
fn an_ignored_yaml_text_that_counts_its_indent_keeps_its_value() {
    becomes(
        "a.yaml",
        &[
            (
                "d:\n#prettier-ignore\n >1\n v\n",
                "d:\n  #prettier-ignore\n  >1\n v\n",
            ),
            (
                "d:\n#prettier-ignore\n |1+\n  v\n\n\ne: f\n",
                "d:\n  #prettier-ignore\n  |1+\n  v\n\n\ne: f\n",
            ),
            (
                "#prettier-ignore\n\u{feff}  - 0:\n    b:\n",
                "#prettier-ignore\n- 0:\n  b:\n",
            ),
        ],
    );
}

#[test]
fn markdown_next_to_open_rows_tags_and_blank_quotes_stays_in_its_block() {
    becomes(
        "a.md",
        &[
            (">{{}}\n[l]:[\ni\n", "> {{}}\n[l]:[\ni\n"),
            (
                ">e||\n>-|-\n>|\n[r]:x\n~\n",
                "> | e   |     |\n> | --- | --- |\n> |\n[r]:x\n~\n",
            ),
            (
                "<!--prettier-ignore-->\n ```\n b\n",
                "<!--prettier-ignore-->\n ```\n b\n",
            ),
            ("{%%}\n*\n**\n", "{%%}\n*\n**\n"),
            (">\"\n>\n{{}}\n", "> \"\n\n{{}}\n"),
            ("> {% x %}\n>\n{% y %}\n", "> {% x %}\n\n{% y %}\n"),
            ("- - > a\n    >\n  b\n", "- - > a\n    >\n  b\n"),
            (": x\n [^1]:\n", ": x\n\n[^1]:\n"),
            ("|||\n|\n    - |-\n", "|||\n|\n    - |-\n"),
            ("- >t\n><0>\n", "- > t\n\n> <0>\n"),
            ("><0>\n    <!--\nk\n", "> <0> <!--\n> k\n"),
            (">\n<0>\n- a\n\n  -\n", ">\n\n<0>\n\n- a\n\n  -\n"),
        ],
    );
}

#[test]
fn a_line_of_an_ignored_yaml_text_never_becomes_a_document_marker() {
    becomes(
        "a.yaml",
        &[
            (
                "#prettier-ignore\n 0\n ...\n",
                "#prettier-ignore\n0\n ...\n",
            ),
            (
                "#prettier-ignore\n   0\n   b\n  --- c\n d\n",
                "#prettier-ignore\n0\n  b\n --- c\nd\n",
            ),
            (
                "#prettier-ignore\n   |\n   b\n   ...\n",
                "#prettier-ignore\n|\n b\n ...\n",
            ),
            (
                "#prettier-ignore\n |\n # b\n",
                "#prettier-ignore\n|\n # b\n",
            ),
            (
                "#prettier-ignore\n --- a: b\n",
                "#prettier-ignore\n? --- a\n: b\n",
            ),
        ],
    );
}

#[test]
fn a_markdown_line_like_a_tag_with_a_number_is_text() {
    becomes(
        "a.md",
        &[
            (
                "<404>\n| a | b |\n| - | - |\n| 1 | 2 |\n",
                "<404>\n\n| a   | b   |\n| --- | --- |\n| 1   | 2   |\n",
            ),
            ("- Step\n<1>\n===\n", "- Step\n  <1>\n  \\===\n"),
            ("<1>\n*\n", "<1> *\n"),
            ("<1>\n2. x\n", "<1> 2. x\n"),
            ("<2fa>\n2. x\n3. y\n\nb\n", "<2fa> 2. x 3. y\n\nb\n"),
            (
                "> <1>\n> <2>\n>\n> - <3>\n>   *a*\n",
                "> <1>\n> <2>\n>\n> - <3>\n>   _a_\n",
            ),
            (
                "```\n<1>\n```\n\n<b>\n*a*\n</b>\n",
                "```\n<1>\n```\n\n<b>\n*a*\n</b>\n",
            ),
        ],
    );
}

#[test]
fn markdown_text_below_a_tag_and_many_definitions_stays_on_the_next_line() {
    let definitions = "[r]:  x\n".repeat(200);
    let page = format!("{{{{x}}}}\n{definitions}text b\n");
    becomes("a.md", &[(&page, &page)]);
}

#[test]
fn markdown_that_continues_an_open_line_or_a_note_stays_there() {
    becomes(
        "a.md",
        &[
            (
                "[^h]:\n\n        a\n\n    b\n",
                "[^h]:\n        a\n\n    b\n",
            ),
            ("> {% x %}\ny\n> z\n", "> {% x %}\ny\n> z\n"),
            (
                "> |a|\n> |-|\n> |\ny\n> z\n",
                "> | a   |\n> | --- |\n> |\ny\n> z\n",
            ),
            ("l||\n-|-\n|\n-\n", "| l   |     |\n| --- | --- |\n|\n-\n"),
            (
                "|a|b|\n|-|-|\n|1|2|\n|\n|3|4|\n",
                "| a   | b   |\n| --- | --- |\n| 1   | 2   |\n|\n|3|4|\n",
            ),
            (
                "g||\n-|-\n|  \n    >\n",
                "| g   |     |\n| --- | --- |\n|  \n    >\n",
            ),
            ("{{}}\n    :\n[l]:[\n", "{{}}\n    :\n[l]:[\n"),
            (">{%%}\n>\n%\n", "> {%%}\n\n%\n"),
            ("- x\n\n+ --\n  * * *\n", "- x\n\n* --\n  ***\n"),
            (
                "|a|b|\n|-|-|\n|1|2|\n|\n| 3 | 4 |\n",
                "| a   | b   |\n| --- | --- |\n| 1   | 2   |\n|\n| 3   | 4   |\n",
            ),
        ],
    );
}

#[test]
fn a_syntax_error_in_toml_is_not_formatted_away() {
    let broken = [
        "t = {\n,\n}\n",
        "\u{feff}\u{feff}a = 1\n",
        "\u{c}\n",
        "a = { b = 1,, }\n",
    ];
    refuses("a.toml", &broken);
    becomes("a.toml", &[("a=1\na=2", "a = 1\na = 2\n"), (" \n\n", "")]);
}
