use rasp_java::lint::checkstyle;

const GROUP: &[&str] = &["CommentsIndentation", "Indentation"];

#[track_caller]
#[cfg(test)]
fn named(name: &str, source: &str, expected: &[&str]) {
    let mut findings: Vec<_> = checkstyle::check(name, source)
        .expect(source)
        .into_iter()
        .filter(|finding| GROUP.contains(&finding.rule))
        .map(|finding| {
            (
                finding.line,
                finding.column.unwrap_or_default(),
                finding.rule,
            )
        })
        .collect();
    findings.sort_unstable();
    let found: Vec<_> = findings
        .iter()
        .map(|(line, column, rule)| format!("{line}:{column} {rule}"))
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn elements_of_several_lines() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    f(new int[] {\n",
            "        a.b(),\n",
            "        a[1]\n",
            "        + 1,\n",
            "        a\n",
            "        + 1\n",
            "    });\n",
            "  }\n",
            "}\n",
        ),
        &["8:9 Indentation"],
    );
}

#[test]
fn comments_at_the_end_of_a_module() {
    named(
        "module-info.java",
        concat!(
            "module a {\n",
            "   // a\n",
            "  requires b;\n",
            "   // b\n",
            "}\n",
        ),
        &["2:4 CommentsIndentation"],
    );
}

#[test]
fn members_and_statements() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "    int a;\n",
            "  void f() {\n",
            "      a();\n",
            "    if (a) {\n",
            "    b();\n",
            "    }\n",
            "    }\n",
            "}\n",
        ),
        &[
            "2:5 Indentation",
            "4:7 Indentation",
            "6:5 Indentation",
            "8:5 Indentation",
        ],
    );
}

#[test]
fn tabs_count_to_the_next_stop() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "	int a;\n",
            "	void f() {\n",
            "		a();\n",
            "	}\n",
            "}\n",
        ),
        &[
            "2:9 Indentation",
            "3:9 Indentation",
            "4:17 Indentation",
            "5:9 Indentation",
        ],
    );
}

#[test]
fn wrapped_lines_need_four_more() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    int a =\n",
            "      1;\n",
            "    int b =\n",
            "        1;\n",
            "    a = b\n",
            "      + c;\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 Indentation", "8:7 Indentation"],
    );
}

#[test]
fn call_arguments_and_parentheses() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a(\n",
            "      b,\n",
            "        c\n",
            "      );\n",
            "    a(b(\n",
            "        c),\n",
            "     d);\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 Indentation", "9:6 Indentation"],
    );
}

#[test]
fn chains() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a.b()\n",
            "      .c()\n",
            "        .d();\n",
            "    return a\n",
            "      .b(c);\n",
            "    a.b()\n",
            "   .c();\n",
            "  }\n",
            "}\n",
        ),
        &["9:4 Indentation"],
    );
}

#[test]
fn lambdas() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a(b -> {\n",
            "        c();\n",
            "    });\n",
            "    a(b,\n",
            "        c -> {\n",
            "          d();\n",
            "        });\n",
            "  }\n",
            "}\n",
        ),
        &["4:9 Indentation"],
    );
}

#[test]
fn anonymous_classes() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a(new B() {\n",
            "        int c;\n",
            "    });\n",
            "    a(new B() {\n",
            "         int c;\n",
            "    });\n",
            "  }\n",
            "}\n",
        ),
        &["7:10 Indentation"],
    );
}

#[test]
fn switches() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    switch (a) {\n",
            "    case 1:\n",
            "      b();\n",
            "      case 2:\n",
            "      b();\n",
            "    }\n",
            "    switch (a) {\n",
            "      case 1 ->\n",
            "        b();\n",
            "      case 2 -> {\n",
            "      b();\n",
            "      }\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &[
            "4:5 Indentation",
            "5:7 Indentation",
            "7:7 Indentation",
            "11:9 Indentation",
            "13:7 Indentation",
        ],
    );
}

#[test]
fn several_cases_on_a_line() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    switch (a) {\n",
            "      case 1:\n",
            "        b();\n",
            "          b(); case 2:\n",
            "        b(); case 3: b();\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &["6:11 Indentation", "7:14 Indentation"],
    );
}

#[test]
fn several_members_on_a_line() {
    named(
        "A.java",
        concat!(
            "class A { class B { int a; } int b; }\n",
            "class C {\n",
            "  int a; class D { int b;\n",
            "  } }\n",
        ),
        &["1:17 Indentation"],
    );
}

#[test]
fn name_of_a_bare_class() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "    class B { }\n",
            "  int a; enum C { D }\n",
            "}\n",
        ),
        &["2:11 Indentation"],
    );
}

#[test]
fn conditions_and_loops() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    if (a\n",
            "      && b) { }\n",
            "    while (a\n",
            "        && b) { }\n",
            "    for (int i = 0;\n",
            "      i < 1;\n",
            "        i++) { }\n",
            "    for (int a :\n",
            "      b) { }\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 Indentation", "8:7 Indentation", "11:7 Indentation"],
    );
}

#[test]
fn header_parentheses_on_their_own_line() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    if\n",
            "        (a) { }\n",
            "    while\n",
            "    (a) { }\n",
            "    try { } catch\n",
            "      (B b) { }\n",
            "    return a\n",
            "      ();\n",
            "  }\n",
            "}\n",
        ),
        &["4:9 Indentation", "8:7 Indentation", "10:7 Indentation"],
    );
}

#[test]
fn headers_of_methods() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f(\n",
            "    int a,\n",
            "      int b\n",
            "    ) { }\n",
            "  void g\n",
            "      () { }\n",
            "  void h()\n",
            "    throws B { }\n",
            "}\n",
        ),
        &[
            "3:5 Indentation",
            "5:5 Indentation",
            "7:7 Indentation",
            "9:5 Indentation",
        ],
    );
}

#[test]
fn records() {
    named(
        "A.java",
        concat!("record A(\n", "  int a,\n", "    int b\n", "  ) { }\n",),
        &["2:3 Indentation", "4:3 Indentation"],
    );
}

#[test]
fn array_initializers() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    int[] a = {\n",
            "    1,\n",
            "      2\n",
            "    };\n",
            "    int[] b = {\n",
            "        a() + 1,\n",
            "         2\n",
            "    };\n",
            "  }\n",
            "}\n",
        ),
        &["4:5 Indentation", "9:10 Indentation"],
    );
}

#[test]
fn elements_that_start_with_a_call() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    f(new int[] {\n",
            "        a.b()\n",
            "            + 1,\n",
            "          a.b() + 1,\n",
            "          1 + a.b()\n",
            "    });\n",
            "  }\n",
            "}\n",
        ),
        &["5:13 Indentation", "7:11 Indentation"],
    );
}

#[test]
fn annotations() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "    @B\n",
            "  int a;\n",
            "  @B(\n",
            "    1)\n",
            "  int b;\n",
            "  @B({\n",
            "    1,\n",
            "     2\n",
            "  })\n",
            "  int c;\n",
            "  @B\n",
            "  .C int d;\n",
            "}\n",
        ),
        &["2:5 Indentation", "5:5 Indentation", "9:6 Indentation"],
    );
}

#[test]
fn labels_and_blocks() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a:\n",
            "    for (;;) { }\n",
            "      b: c();\n",
            "      {\n",
            "      a();\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &["5:7 Indentation", "6:7 Indentation"],
    );
}

#[test]
fn try_with_resources() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    try (A a = b;\n",
            "      A c = d) {\n",
            "      e();\n",
            "      } finally {\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 Indentation", "6:7 Indentation"],
    );
}

#[test]
fn text_blocks() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a = \"\"\"\n",
            "    b\n",
            "      \"\"\";\n",
            "    a = \"\"\"\n",
            "    b\n",
            "        \"\"\";\n",
            "  }\n",
            "}\n",
        ),
        &["5:7 Indentation"],
    );
}

#[test]
fn imports() {
    named(
        "A.java",
        concat!(
            "import a.B;\n",
            "  import a.C;\n",
            "  import static a.D.e;\n",
            "\n",
            "class A { }\n",
        ),
        &["2:3 Indentation"],
    );
}

#[test]
fn one_finding_per_line() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "  a(); if (b) { c(); }\n",
            "  if (a) { b(); } c();\n",
            "  }\n",
            "}\n",
        ),
        &["3:3 Indentation", "4:19 Indentation"],
    );
}

#[test]
fn later_variables() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    int a = 1,\n",
            "      b = 2,\n",
            "        c = 3;\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 Indentation"],
    );
}

#[test]
fn windows_line_ends_and_wide_characters() {
    named(
        "A.java",
        concat!(
            "class A {\r\n",
            "  void f() {\r\n",
            "    a(\"日😀\", b ->\r\n",
            "  { h(); });\r\n",
            "  }\r\n",
            "}\r\n",
        ),
        &["4:3 Indentation"],
    );
}

#[test]
fn comments_before_statements() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "      // a\n",
            "    a();\n",
            "    // b\n",
            "    b();\n",
            "    a(\n",
            "      // c\n",
            "        b);\n",
            "    a(); // d\n",
            "  }\n",
            "}\n",
        ),
        &["8:7 CommentsIndentation"],
    );
}

#[test]
fn comments_at_the_end_of_a_block() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    a();\n",
            "      // a\n",
            "    if (a) {\n",
            "    // b\n",
            "    }\n",
            "    /* c */\n",
            "  }\n",
            "}\n",
        ),
        &["4:7 CommentsIndentation"],
    );
}

#[test]
fn comments_that_share_a_column() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "      // a\n",
            "      // b\n",
            "    a();\n",
            "      // c\n",
            "    // d\n",
            "    a();\n",
            "  }\n",
            "}\n",
        ),
        &[],
    );
}

#[test]
fn comments_in_switches() {
    named(
        "A.java",
        concat!(
            "class A {\n",
            "  void f() {\n",
            "    switch (a) {\n",
            "      // a\n",
            "      case 1:\n",
            "        b();\n",
            "        // b\n",
            "      // c\n",
            "\n",
            "          // d\n",
            "      case 2:\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &["10:11 CommentsIndentation"],
    );
}
