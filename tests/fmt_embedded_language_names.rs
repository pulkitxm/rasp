#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"<script module="h" lang="wxs">
var a = {b:1
}
</script>

<style lang="pcss">
a{b:c}
</style>
"#;

const FENCES: &str =
    "```pcss\na{b:c}\n```\n\n```wxss\na{b:c}\n```\n\n```graphqls\ntype A{b:C}\n```\n";

#[test]
fn vue_blocks_match_prettier() {
    assert_matches_prettier("input.vue", SOURCE);
}

#[test]
fn markdown_fences_match_prettier() {
    assert_matches_prettier("input.md", FENCES);
}
