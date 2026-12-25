#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

fn assert_formats(cases: &[(&str, &str)]) {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, formatted) in cases {
        for source in [source, formatted] {
            let output = prettier::format_stdin(rasp, &["fmt"], "a.ts", source);
            assert_eq!(output.status.code(), Some(0), "{source}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                *formatted,
                "{source}"
            );
        }
    }
}

#[test]
fn a_comment_of_several_lines_in_a_type_of_one_member_never_ends_the_type() {
    assert_formats(&[
        (
            include_str!("fixtures/fuzz/comment-lines-in-single-member-array.ts"),
            "type X = A[/* c\n d */];\n",
        ),
        (
            "let a: (& (A /* c\n d */))['a'];\n",
            "let a: A[/* c\n d */ \"a\"];\n",
        ),
        (
            "type X = (| (& (() => A /* c\n d */)))[];\n",
            "type X = (() => A)[/* c\n d */];\n",
        ),
        (
            "type X = (| (A | B /* c\n d */))[];\n",
            "type X = (\n  | A\n  | B /* c\n d */\n)[];\n",
        ),
        (
            "type X = (A // c\n /* d\n e */)['a'];\n",
            "type X = A[ // c\n  /* d\n e */\n  \"a\"\n];\n",
        ),
        (
            "type X = ((A // c\n) /* d */ /* e\n f */)[];\n",
            "type X = A[]; // c\n/* d */\n/* e\n f */\n",
        ),
    ]);
}

#[test]
fn a_suppressed_type_before_a_comment_of_several_lines_stays_as_written() {
    assert_formats(&[
        (
            include_str!("fixtures/fuzz/ignored-type-before-comment-lines.ts"),
            "type X = (A|B /* c\n d */) /* prettier-ignore */ ['a'];\n",
        ),
        (
            "let a:(A /* prettier-ignore */)[/* c\n d */]=1\n",
            "let a: A /* prettier-ignore */[/* c\n d */] = 1;\n",
        ),
        (
            "type X = (A /* prettier-ignore */ /* c\n d */) extends B?C:D\n",
            "type X = (A /* prettier-ignore */ /* c\n d */) extends B?C:D;\n",
        ),
        (
            "type X = A <B> [/* c\n d */ /* prettier-ignore */ 'a'];\n",
            "type X = A<B>[/* c\n d */ /* prettier-ignore */ 'a'];\n",
        ),
    ]);
}

#[test]
fn line_comments_behind_a_keyword_or_a_bracket_stay_in_order() {
    assert_formats(&[
        (
            include_str!("fixtures/fuzz/comment-lines-behind-extends.ts"),
            "type X =\n  A extends // a\n  // b\n  C\n    ? 1\n    : 2;\n",
        ),
        (
            "type X = A extends // a\n// b\n// c\n(C | D)[] ? 1 : 2;\n",
            "type X =\n  A extends // a\n  // b\n  // c\n  (C | D)[]\n    ? 1\n    : 2;\n",
        ),
        (
            "type X = A extends\n// a\n// prettier-ignore\n{a,b} ? 1 : 2;\n",
            "type X =\n  A extends // a\n  // prettier-ignore\n  {a,b}\n    ? 1\n    : 2;\n",
        ),
        (
            "function f(x): x is\n// a\n// b\n A | B {}\n",
            "function f(x): x is\n  // a\n  // b\n  A | B {}\n",
        ),
        (
            "function f(x): asserts x is\n// a\n// b\n A {}\n",
            "function f(x): asserts x is\n  // a\n  // b\n  A {}\n",
        ),
        (
            "class C { n(): asserts this is // a\n// b\nB { return 1 } }\n",
            "class C {\n  n(): asserts this is // a\n    // b\n    B {\n    return 1;\n  }\n}\n",
        ),
        (
            "type X = A extends\n// a\n// prettier-ignore\nC|D ? 1 : 2;\n",
            "type X =\n  A extends // a\n  // prettier-ignore\n  C|D\n    ? 1\n    : 2;\n",
        ),
        (
            "function f(x): asserts x /* a\n b */ is A {}\n",
            "function f(x): asserts x /* a\n b */ is A {}\n",
        ),
        (
            "type X = A[ // a\n// b\n'c'];\n",
            "type X = A[ // a\n  // b\n  \"c\"\n];\n",
        ),
    ]);
}

#[test]
fn a_comment_behind_a_suppressed_arrow_body_is_printed_once() {
    assert_formats(&[
        (
            include_str!("fixtures/fuzz/comment-behind-ignored-arrow-body.ts"),
            "const f = () =>\n  // prettier-ignore\n  ({a,b} // c\n  );\n",
        ),
        (
            "const f = () => (\n// prettier-ignore\n{a,b} /* c */ // d\n); // e\n",
            "const f = () =>\n  // prettier-ignore\n  ({a,b} /* c */ // d\n  ); // e\n",
        ),
        (
            "class A { p = () => (\n// prettier-ignore\n{a,b} // c\n); // d\n}\n",
            "class A {\n  p = () =>\n    // prettier-ignore\n    ({a,b} // c\n    ); // d\n}\n",
        ),
    ]);
}

#[test]
fn a_line_comment_behind_a_type_goes_where_prettier_puts_it() {
    prettier::assert_matches_prettier(
        "a.ts",
        "type X = (A // c\n)['a'];\ntype Y = A extends B // c\n ? 1 : 2;\ntype Z = (| (A // c\n))[];\n",
    );
}

#[test]
fn a_line_comment_before_a_template_type_stays_outside_the_template() {
    assert_formats(&[
        (
            "type A<T> = T extends // c\n  `a${infer B}` ? B : 2;\n",
            "type A<T> =\n  T extends // c\n  `a${infer B}`\n    ? B\n    : 2;\n",
        ),
        (
            "type A = { a: 1 } & // c\n  `a${B}`;\n",
            "type A = {\n  a: 1;\n} & // c\n`a${B}`;\n",
        ),
    ]);
}

#[test]
fn a_suppressed_union_of_one_member_keeps_the_parentheses_it_needs() {
    assert_formats(&[
        (
            "type A = (\n  // prettier-ignore\n  | keyof C)[];\n",
            "type A = // prettier-ignore\n  (| keyof C)[];\n",
        ),
        (
            "type A = (\n  /* prettier-ignore */\n  & readonly   C[])['a'];\n",
            "type A = /* prettier-ignore */ (& readonly   C[])[\"a\"];\n",
        ),
        (
            "type A = keyof (\n// prettier-ignore\n| Y);\n",
            "type A = keyof // prettier-ignore\n(| Y);\n",
        ),
    ]);
}

#[test]
fn line_comments_behind_a_check_type_of_several_lines_print_as_in_prettier() {
    prettier::assert_matches_prettier(
        "union-to-intersection.ts",
        "export type UnionToIntersection<Union> = (
  // Always true, to convert the union into a distributive conditional type.
  Union extends unknown
    ? (distributedUnion: Union) => void
    : never
  // Infer the intersection type, since TypeScript represents the positional
  // arguments of unions of functions as an intersection of the union.
) extends ((mergedIntersection: infer Intersection) => void)
  ? Intersection & Union
  : never;
",
    );
}

#[test]
fn a_comment_in_the_braces_of_a_template_type_stays_in_them() {
    assert_formats(&[
        (
            "type A = `x${| (B | C)\n// c\n}y${D}`;\n",
            "type A = `x${\n  | B\n  | C\n// c\n}y${D}`;\n",
        ),
        (
            "type A = `x${| B // prettier-ignore\n}y`;\n",
            "type A =\n  `x${| B // prettier-ignore\n  }y`;\n",
        ),
    ]);
}

#[test]
fn every_comment_around_an_ignored_member_prints_once() {
    assert_formats(&[
        (
            "type A = // a\n| ( /* prettier-ignore */\nB  |  C ) /* c */ ;\n",
            "type A =\n  // a\n  /* prettier-ignore */\n  B  |  C /* c */;\n",
        ),
        (
            "type A = ( | // prettier-ignore\n( B  |  C ) /* c */\n) [ ] ;\n",
            "type A = // prettier-ignore\n  (B  |  C) /* c */[];\n",
        ),
        (
            "type A = // prettier-ignore\n| ( B  |  C /* b */ ) /* c */ ;\n",
            "type A = // prettier-ignore\n  | ( B  |  C /* b */ ) /* c */;\n",
        ),
    ]);
}

#[test]
fn a_union_behind_is_gets_one_space() {
    prettier::assert_matches_prettier(
        "guards.d.ts",
        "declare const isText: (value: any) => value is string  |  number;
declare function ifError(value: unknown): asserts value  is  null | undefined;
declare function isPair(value: unknown): value is  A & B;
",
    );
}

#[test]
fn a_brace_in_a_comment_does_not_end_the_braces_of_a_template_type() {
    assert_formats(&[
        (
            "let x: `${M[\"k\"] // } one\n// two\n}y${B}`;\n",
            "let x: `${M[\"k\"] // } one\n// two\n}y${B}`;\n",
        ),
        (
            "let x: `${1 // } one\n\n  // two\n}`;\n",
            "let x: `${1 // } one\n\n// two\n}`;\n",
        ),
        (
            "type A = `${G<A> // } one\n// two\n}y${B}`;\n",
            "type A =\n  `${G<A> // } one\n  // two\n  }y${B}`;\n",
        ),
    ]);
}
