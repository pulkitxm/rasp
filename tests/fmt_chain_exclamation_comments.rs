#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

#[test]
fn an_exclamation_mark_behind_a_comment_stays_on_the_line_of_its_operand() {
    assert_matches_prettier(
        "found.ts",
        include_str!("fixtures/fuzz/comment-before-exclamation-mark-in-chain.ts"),
    );
    for source in [
        "a=projects.get(b)/* c */!.targets.get(d).production",
        "a=projects.get(b)/* c */!.b.get(d)",
        "a=projects.get(b)/* c */!.b",
        "a=projects.get(b)/* c */!",
        "a=projects.get(b)/* c */![0].targets.get(d)!.x",
        "a=projects.get(b)/* c */!().targets.get(d)!.x",
        "a=projects.get(b)!/* c */!.targets.get(d)!.production",
        "a=projects.get(b)!/* c */.targets.get(d)!.production",
        "a=projects.get(b)/* c */!/* d */.targets.get(d).run()",
        "a=projects.get(b).x/* c */!.targets.get(d).run()",
        "a=projects/* c */!.get(b).targets.get(d).run()",
        "this.x/* c */!.b.get(d).run()",
        "x.abc/* c */!.get(b).c()",
        "this.x/* c */!.get(b)",
        "a.x/* c */![b].b.get(c).run()",
        "a=(projects.get(b)// c\n)!.targets.get(d).run()",
        "a=(projects.get(b) as X)/* c */!.targets.get(d).run()",
        "(a?.b // c\n)!.get(b)",
        "a=projects.#b/* c */!.targets.get(d).run()",
        "a=projects?.get(b)/* c */!.targets?.get(d).run()",
        "projects.get(b)/* c */!.targets.get(d).run().then(x)",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa=projects.get(b)/* c */!.targets.get(d).run().then(xxxxxx)",
    ] {
        assert_matches_prettier("chain.ts", source);
    }
}

#[test]
fn an_exclamation_mark_behind_a_comment_starts_no_statement() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = include_str!("fixtures/fuzz/comment-before-exclamation-mark-and-bracket.ts");
    let output = prettier::format_stdin(rasp, &["fmt"], "bracket.ts", source);
    assert_eq!(output.status.code(), Some(0));
    let formatted = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(
        formatted,
        "u = a
  .b! /* c3 */!
  // c1
  [i].get(b)
  .run()
  .x();
"
    );
    let output = prettier::format_stdin(rasp, &["fmt"], "bracket.ts", &formatted);
    assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
}

#[test]
fn an_optional_chain_in_parentheses_before_an_exclamation_mark_breaks_no_line() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for text in [
        "(p?.q) /* c */!.get(b);\n",
        "(p?.q) /* c */!.b.get(c).run();\n",
        "a = (projects?.get(b)) /* c */!.targets.get(d).run();\n",
    ] {
        let output = prettier::format_stdin(rasp, &["fmt"], "optional.ts", text);
        assert_eq!(output.status.code(), Some(0), "{text}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), text);
    }
}
