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
    assert_matches_prettier(
        "bracket.ts",
        include_str!("fixtures/fuzz/comment-before-exclamation-mark-and-bracket.ts"),
    );
}

#[test]
fn an_optional_chain_in_parentheses_before_an_exclamation_mark_breaks_no_line() {
    for text in [
        "(p?.q) /* c */!.get(b);\n",
        "(p?.q) /* c */!.b.get(c).run();\n",
        "a = (projects?.get(b)) /* c */!.targets.get(d).run();\n",
    ] {
        assert_matches_prettier("optional.ts", text);
    }
}
