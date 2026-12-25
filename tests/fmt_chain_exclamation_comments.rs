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
        "a=projects.#b/* c */!.targets.get(d).run()",
        "a=projects?.get(b)/* c */!.targets?.get(d).run()",
        "projects.get(b)/* c */!.targets.get(d).run().then(x)",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa=projects.get(b)/* c */!.targets.get(d).run().then(xxxxxx)",
    ] {
        assert_matches_prettier("chain.ts", source);
    }
}
